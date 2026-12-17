//! 进程内常驻单 WS CDP 客户端（对齐 cdp.cjs，去 node.exe subprocess）。
//! 方法序列与语义等价 cdp.cjs：Runtime.evaluate / Page.navigate / Page.enable /
//! Input.insertText / Input.dispatchKeyEvent / Page.printToPDF。
use contract::error::{engine_failed, ApiError};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// 常驻 CDP 客户端：单连接、id 自增、同步等待 JSON-RPC 响应。
pub struct CdpClient {
    ws: Ws,
    next_id: u64,
}

impl CdpClient {
    /// 连到本机 CDP 端口，优先 boss 页 target，其次非 about:blank（等价 cdp.cjs:pickTarget）。
    pub async fn connect(port: u16) -> Result<Self, ApiError> {
        let list: Value = reqwest::get(format!("http://127.0.0.1:{}/json/list", port))
            .await
            .map_err(|e| engine_failed(format!("cdp /json/list: {}", e)))?
            .json()
            .await
            .map_err(|e| engine_failed(format!("cdp /json/list json: {}", e)))?;
        let pages = list.as_array().ok_or_else(|| engine_failed("no page target"))?;
        let pick = pages
            .iter()
            .find(|t| t.get("type").and_then(|v| v.as_str()) == Some("page")
                && t.get("url").and_then(|v| v.as_str()).map(|u| u.contains("zhipin.com")).unwrap_or(false))
            .or_else(|| pages.iter().find(|t| {
                t.get("type").and_then(|v| v.as_str()) == Some("page")
                    && t.get("url").and_then(|v| v.as_str())
                        .map(|u| !u.starts_with("about:blank")).unwrap_or(false)
            }))
            .or_else(|| pages.iter().find(|t| t.get("type").and_then(|v| v.as_str()) == Some("page")))
            .ok_or_else(|| engine_failed("no page target"))?;
        let ws_url = pick.get("webSocketDebuggerUrl").and_then(|v| v.as_str())
            .ok_or_else(|| engine_failed("target missing webSocketDebuggerUrl"))?;
        let (ws, _) = connect_async(ws_url)
            .await
            .map_err(|e| engine_failed(format!("ws connect: {}", e)))?;
        Ok(Self { ws, next_id: 0 })
    }

    /// JSON-RPC send：等价 cdp.cjs CDP.send（id 自增 + 等待匹配响应 + 60s 超时）。
    async fn send(&mut self, method: &str, params: Value, timeout_ms: u64) -> Result<Value, ApiError> {
        self.next_id += 1;
        let id = self.next_id;
        let req = json!({"id": id, "method": method, "params": params});
        self.ws.send(Message::Text(req.to_string())).await
            .map_err(|e| engine_failed(format!("ws send {}: {}", method, e)))?;
        let fut = async {
            loop {
                match self.ws.next().await {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(msg) = serde_json::from_str::<Value>(&txt) {
                            if msg.get("id").and_then(|v| v.as_u64()) == Some(id) {
                                if let Some(err) = msg.get("error") {
                                    return Err(engine_failed(format!("{}: {}", method, err)));
                                }
                                return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
                            }
                        }
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return Err(engine_failed(format!("ws recv {}: {}", method, e))),
                    None => return Err(engine_failed("ws closed")),
                }
            }
        };
        match tokio::time::timeout(Duration::from_millis(timeout_ms), fut).await {
            Ok(r) => r,
            Err(_) => Err(engine_failed(format!("timeout: {}", method))),
        }
    }

    /// Runtime.evaluate（awaitPromise/returnByValue/userGesture，120s 超时）。
    pub async fn evaluate(&mut self, js: &str) -> Result<Value, ApiError> {
        let r = self.send(
            "Runtime.evaluate",
            json!({"expression": js, "awaitPromise": true, "returnByValue": true, "userGesture": true}),
            120_000,
        ).await?;
        if let Some(details) = r.get("exceptionDetails") {
            let desc = details.get("exception").and_then(|e| e.get("description")).and_then(|v| v.as_str())
                .or_else(|| details.get("text").and_then(|v| v.as_str())).unwrap_or("js exception");
            return Err(engine_failed(format!("JS exception: {}", desc)));
        }
        Ok(r.get("result").and_then(|v| v.get("value").cloned()).unwrap_or(Value::Null))
    }

    /// 语法糖：evaluate 并把结果转为字符串（等价 cdp.cjs evalJs 返回 value）。
    pub async fn js(&mut self, expression: &str) -> Result<String, ApiError> {
        let v = self.evaluate(expression).await?;
        Ok(match v {
            Value::String(s) => s,
            Value::Null => String::new(),
            other => other.to_string(),
        })
    }

    /// Page.navigate（先 Page.enable）。
    pub async fn navigate(&mut self, url: &str) -> Result<(), ApiError> {
        let _ = self.send("Page.enable", json!({}), 60_000).await;
        self.send("Page.navigate", json!({"url": url}), 60_000).await?;
        Ok(())
    }

    /// 等 document.readyState == complete（等价 cdp.cjs goto 轮询，最多 30s）。
    pub async fn wait_ready(&mut self) -> Result<(), ApiError> {
        for _ in 0..150 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if let Ok(s) = self.js("document.readyState").await {
                if s == "complete" { return Ok(()); }
            }
        }
        Err(engine_failed("readyState timeout"))
    }

    /// 等价于某个 JS 表达式变为真（对齐基线 src/cdp.py:97-109 wait）。
    /// 关键：对表达式做布尔包裹 `!!({expr})`，使元素型表达式（如 querySelector）返回布尔值；
    /// 否则 evaluate 返回对象，as_bool() 恒为 None → 恒 false（真实投递链路不可用）。
    pub async fn wait(&mut self, expression: &str, timeout_ms: u64) -> Result<bool, ApiError> {
        let wrapped = format!(
            "(() => {{ try {{ return !!({expression}); }} catch(e) {{ return false; }} }})()"
        );
        let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            if let Ok(v) = self.evaluate(&wrapped).await {
                if v.as_bool().unwrap_or(false) { return Ok(true); }
            }
            if tokio::time::Instant::now() >= deadline { break; }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Ok(false)
    }

    /// Input.insertText（等价 cdp.cjs type 命令的文本输入）。
    pub async fn insert_text(&mut self, text: &str) -> Result<(), ApiError> {
        self.send("Input.insertText", json!({"text": text}), 60_000).await?;
        Ok(())
    }

    /// Input.dispatchKeyEvent（Enter/Backspace 等，等价 cdp.cjs）。
    pub async fn key_event(&mut self, key: &str, code: &str, vk: i64) -> Result<(), ApiError> {
        for typ in ["keyDown", "keyUp"] {
            self.send("Input.dispatchKeyEvent",
                json!({"type": typ, "key": key, "code": code, "windowsVirtualKeyCode": vk}), 60_000).await?;
        }
        Ok(())
    }

    /// Page.printToPDF：base64 解码为字节（等价 cdp.cjs printpdf / shot）。
    pub async fn print_to_pdf(&mut self) -> Result<Vec<u8>, ApiError> {
        let _ = self.send("Page.enable", json!({}), 60_000).await;
        let r = self.send("Page.printToPDF", json!({
            "printBackground": true, "preferCSSPageSize": true,
            "marginTop": 0, "marginBottom": 0, "marginLeft": 0, "marginRight": 0,
        }), 60_000).await?;
        let b64 = r.get("data").and_then(|v| v.as_str())
            .ok_or_else(|| engine_failed("printToPDF no data"))?;
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.decode(b64)
            .map_err(|e| engine_failed(format!("pdf base64: {}", e)))
    }
}
