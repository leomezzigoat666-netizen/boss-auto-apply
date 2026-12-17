//! engine crate 集成测试：本地假 9222（mock CDP WS + /json/list）验证 CDP 行为等价。
//!
//! 覆盖 TASK-04 必测回归：
//! - CR-001：`CdpClient::wait()` 对元素型表达式（querySelector）必须做 `!!(expr)` 布尔包裹，
//!   使 `open_chat` 在输入框存在时返回 `ok`；裸 `evaluate(querySelector)` 返回对象 → 非 true。
//! - CR-004：`send_text` 对含中文字符的 text-mismatch 长文本按字符截断，不 panic。
//! - 调用序列 / JS 片段原文 / evaluate 参数（awaitPromise/returnByValue/userGesture）。
//!
//! 全程本地 loopback 假服务，不连真实 9222 / 真实 Boss 页面 / 不发起任何真实投递。

use engine::{open_chat, open_job, send_text, CdpClient, Job};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone)]
struct MockCfg {
    /// GOT_JS（读取输入框文本）返回值，用于模拟输入核对不一致（CR-004 中文长文本）。
    got_text: String,
    /// OPEN_JOB_JS 返回的 JSON 字符串。
    open_job: String,
    /// SEARCH_JS 返回的卡片数组 JSON 字符串。
    cards: String,
}

impl Default for MockCfg {
    fn default() -> Self {
        Self {
            got_text: "你好世界测试".to_string(),
            open_job: json!({
                "title": "测试工程师",
                "jd": "python sql redis",
                "closed": false,
                "btn": true,
                "friend": null
            })
            .to_string(),
            cards: "[]".to_string(),
        }
    }
}

type Recorder = Arc<Mutex<Vec<Value>>>;

fn str_val(s: &str) -> Value {
    json!({ "type": "string", "value": s })
}
fn bool_val(b: bool) -> Value {
    json!({ "type": "boolean", "value": b })
}
fn obj_val() -> Value {
    json!({ "type": "object", "value": {} })
}

fn is_wrapped(expr: &str) -> bool {
    expr.contains("return !!(")
}

/// 模拟浏览器对 `Runtime.evaluate` 的标准化返回值（result.result 对象）。
fn eval_result_value(expr: &str, cfg: &MockCfg) -> Value {
    // 1) OPEN_JOB_JS（含 job-banner）
    if expr.contains("job-banner") {
        return str_val(&cfg.open_job);
    }
    // 2) 弹窗确认检测 POP_JS
    if expr.contains("greet-pop") {
        return bool_val(false);
    }
    // 3) location.href
    if expr.contains("location.href") {
        return str_val("https://www.zhipin.com/web/geek/chat?ka=1");
    }
    // 4) 立即沟通点击 CLICK_JS
    if expr.contains("btn-startchat") && expr.contains("click") {
        return str_val("ok");
    }
    // 5) 已发送消息读取 LAST_JS
    if expr.contains("item-myself") {
        return str_val(&cfg.got_text);
    }
    // 6) 清空输入框 CLEAR_JS（含 innerHTML）
    if expr.contains("innerHTML") {
        return str_val("0");
    }
    // 7) 输入框核对 GOT_JS（含 .chat-input + innerText，且不是布尔包裹）
    if expr.contains(".chat-input") && expr.contains("innerText") && !is_wrapped(expr) {
        return str_val(&cfg.got_text);
    }
    // 8) 发送按钮态 BTN_JS
    if expr.contains("btn-send") && expr.contains("className") {
        return str_val("ready");
    }
    // 9) 点击发送 CLICK_SEND_JS
    if expr.contains("clicked") {
        return str_val("clicked");
    }
    // 10) SEARCH_JS（含 job-card-box + JSON.stringify）
    if expr.contains("job-card-box") && expr.contains("JSON.stringify") {
        return str_val(&cfg.cards);
    }
    // 11) 等待输入框（元素型表达式）：仅布尔包裹时返回 true（CR-001 关键）
    if expr.contains(".chat-input") {
        return if is_wrapped(expr) { bool_val(true) } else { obj_val() };
    }
    // 12) 等待详情 JD 块（元素型表达式）
    if expr.contains("job-sec-text") || expr.contains("job-detail-section") {
        return bool_val(true);
    }
    // 13) 等待搜索卡片数量 > 0（布尔型表达式）
    if expr.contains("job-card-box") {
        return bool_val(true);
    }
    // 14) READY 状态
    if expr.contains("document.readyState") {
        return str_val("complete");
    }
    Value::Null
}

async fn serve_ws<S>(ws: tokio_tungstenite::WebSocketStream<S>, cfg: Arc<MockCfg>, rec: Recorder)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut write, mut read) = ws.split();
    while let Some(msg) = read.next().await {
        match msg {
            Ok(Message::Text(txt)) => {
                let req: Value = serde_json::from_str(&txt).unwrap_or(Value::Null);
                rec.lock().unwrap().push(req.clone());
                let id = req.get("id").cloned().unwrap_or(json!(0));
                let method = req
                    .get("method")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let resp = if method == "Runtime.evaluate" {
                    let expr = req
                        .pointer("/params/expression")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    json!({ "id": id, "result": { "result": eval_result_value(expr, &cfg) } })
                } else {
                    json!({ "id": id, "result": {} })
                };
                if write.send(Message::Text(resp.to_string())).await.is_err() {
                    break;
                }
            }
            Ok(Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }
}

async fn handle_conn(stream: tokio::net::TcpStream, port: u16, cfg: Arc<MockCfg>, rec: Recorder) {
    let mut peekbuf = [0u8; 4096];
    let mut n = 0usize;
    for _ in 0..100 {
        n = stream.peek(&mut peekbuf).await.unwrap_or(0);
        if n > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let head = String::from_utf8_lossy(&peekbuf[..n]).to_lowercase();
    if head.contains("upgrade: websocket") {
        if let Ok(ws) = tokio_tungstenite::accept_async(stream).await {
            serve_ws(ws, cfg, rec).await;
        }
    } else {
        let mut stream = stream;
        let mut buf = vec![0u8; 4096];
        let _ = stream.read(&mut buf).await;
        let first = String::from_utf8_lossy(&buf);
        let path = first
            .lines()
            .next()
            .unwrap_or("")
            .split_whitespace()
            .nth(1)
            .unwrap_or("/")
            .to_string();
        let body = if path.starts_with("/json/list") {
            json!([{
                "type": "page",
                "url": "https://www.zhipin.com/web/geek/jobs?query=x",
                "title": "jobs",
                "webSocketDebuggerUrl": format!("ws://127.0.0.1:{}/devtools/page/1", port)
            }])
            .to_string()
        } else if path.starts_with("/json/version") {
            json!({
                "Browser": "Chrome/120.0.0.0",
                "webSocketDebuggerUrl": format!("ws://127.0.0.1:{}/devtools/browser/1", port)
            })
            .to_string()
        } else {
            "{}".to_string()
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.flush().await;
    }
}

/// 本机 Windows 可能启用了系统代理（127.0.0.1:7890），reqwest 默认会遵循系统代理，
/// 导致对 127.0.0.1 假服务发起连接时被错误路由。测试期显式把本地地址加入 NO_PROXY 绕过。
fn ensure_no_proxy() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
        std::env::set_var("no_proxy", "127.0.0.1,localhost");
    });
}

/// 拉起假 9222：返回 (端口, 请求记录)。
async fn spawn_fake_cdp(cfg: MockCfg) -> (u16, Recorder) {
    ensure_no_proxy();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind fake cdp");
    let port = listener.local_addr().unwrap().port();
    let rec: Recorder = Arc::new(Mutex::new(Vec::new()));
    let cfg = Arc::new(cfg);
    let rec2 = rec.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { break };
            let cfg = cfg.clone();
            let rec = rec2.clone();
            tokio::spawn(async move {
                handle_conn(stream, port, cfg, rec).await;
            });
        }
    });
    // 让 accept 循环先就绪（连接会进入 backlog，但给一点调度时间更稳）
    tokio::time::sleep(Duration::from_millis(20)).await;
    (port, rec)
}

// ---------------------------------------------------------------------------
// CR-001：wait() 元素型表达式布尔包裹 → open_chat 返回 ok
// ---------------------------------------------------------------------------
#[tokio::test]
async fn cr001_open_chat_element_wait_returns_ok() {
    let (port, rec) = spawn_fake_cdp(MockCfg::default()).await;
    let mut client = CdpClient::connect(port).await.expect("connect fake cdp");

    let r = open_chat(&mut client).await.expect("open_chat");
    assert_eq!(r, "ok", "输入框存在时 open_chat 必须返回 ok（CR-001）");

    let calls = rec.lock().unwrap().clone();
    let evals: Vec<&Value> = calls
        .iter()
        .filter(|c| c.get("method").and_then(|v| v.as_str()) == Some("Runtime.evaluate"))
        .collect();

    // wait() 必须对表达式做 !! 布尔包裹（否则元素型表达式 evaluate 得对象 → 恒 false）
    let wait_call = evals.iter().find(|c| {
        let e = c.pointer("/params/expression").and_then(|v| v.as_str()).unwrap_or("");
        e.contains("chat-input")
    });
    let wait_call = wait_call.expect("未观察到等待输入框的 Runtime.evaluate 调用");
    let wait_expr = wait_call.pointer("/params/expression").and_then(|v| v.as_str()).unwrap();
    assert!(
        wait_expr.contains("return !!(") && wait_expr.contains("document.querySelector('.chat-input')"),
        "wait() 未对元素型表达式做 !! 布尔包裹 (CR-001): {wait_expr}"
    );
    // evaluate 参数契约
    assert_eq!(wait_call.pointer("/params/awaitPromise").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(wait_call.pointer("/params/returnByValue").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(wait_call.pointer("/params/userGesture").and_then(|v| v.as_bool()), Some(true));

    // 对照：裸 evaluate(querySelector) 得到对象而非 true（证明布尔包裹是必要的）
    let raw = client
        .evaluate("document.querySelector('.chat-input')")
        .await
        .expect("raw evaluate");
    assert!(raw.as_bool() != Some(true), "裸元素型表达式不应为真值: {raw}");
}

// ---------------------------------------------------------------------------
// CR-004：send_text 对中文 text-mismatch 长文本按字符截断，不 panic
// ---------------------------------------------------------------------------
#[tokio::test]
async fn cr004_send_text_chinese_long_mismatch_no_panic() {
    let mut cfg = MockCfg::default();
    cfg.got_text = "这是一段足够长的中文文本用于测试字符截断不会因为字节边界而崩溃".repeat(3);
    let (port, _rec) = spawn_fake_cdp(cfg).await;
    let mut client = CdpClient::connect(port).await.expect("connect fake cdp");

    let text = "您好，我熟悉 Python 与 SQL";
    let r = send_text(&mut client, text).await.expect("send_text");
    assert!(r.starts_with("text-mismatch:"), "应命中文本核对不一致分支: {r}");
    let head = r.trim_start_matches("text-mismatch:");
    assert_eq!(head.chars().count(), 40, "应按字符截断到 40，而非字节切片: {head}");
}

// ---------------------------------------------------------------------------
// JSON-RPC 调用序列 + JS 片段原文迁移 + 结果串解析
// ---------------------------------------------------------------------------
#[tokio::test]
async fn open_job_uses_expected_rpc_sequence_and_js() {
    let cfg = MockCfg {
        open_job: json!({
            "title": "高级工程师 100-200元/天",
            "jd": "python sql redis",
            "closed": false,
            "btn": true,
            "friend": null
        })
        .to_string(),
        ..MockCfg::default()
    };
    let (port, rec) = spawn_fake_cdp(cfg).await;
    let mut client = CdpClient::connect(port).await.expect("connect fake cdp");

    let mut job = Job::from_json(&json!({
        "title": "原始标题",
        "url": "https://www.zhipin.com/job_detail/abc.html",
        "company": "C",
        "area": "深圳"
    }));
    open_job(&mut client, &mut job).await.expect("open_job");

    assert_eq!(job.jd, "python sql redis");
    assert!(!job.closed);
    assert!(job.has_btn);
    assert_eq!(job.title, "高级工程师", "尾部 '100-200元/天' 应被清理");

    let calls = rec.lock().unwrap().clone();
    let methods: Vec<String> = calls
        .iter()
        .filter_map(|c| c.get("method").and_then(|v| v.as_str()).map(str::to_string))
        .collect();
    assert_eq!(
        methods,
        vec!["Page.enable", "Page.navigate", "Runtime.evaluate", "Runtime.evaluate"],
        "navigate → Page.enable + Page.navigate；wait → evaluate；js(OPEN_JOB_JS) → evaluate"
    );

    // OPEN_JOB_JS 原文迁移：第二次 evaluate 应含原始选择器与字段
    let open_job_expr = calls
        .iter()
        .filter(|c| c.get("method").and_then(|v| v.as_str()) == Some("Runtime.evaluate"))
        .nth(1)
        .and_then(|c| c.pointer("/params/expression").and_then(|v| v.as_str()))
        .unwrap_or("");
    assert!(open_job_expr.contains(".job-banner .name h1"), "JS 片段应有原始选择器: {open_job_expr}");
    assert!(open_job_expr.contains("JSON.stringify"));
    assert!(open_job_expr.contains("a.btn-startchat"));
}
