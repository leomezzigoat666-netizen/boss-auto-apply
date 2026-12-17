//! 浏览器登录授权服务（对齐 browser_service.py，红线：不读/不回传 Cookie）。
//! status 仅消费 9222 的 /json/version 与 /json/list 的 URL/title。
use crate::AppContext;
use contract::constants::CDP_PORT;
use contract::error::{browser_failed, ApiError};
use contract::models::{BrowserStatus, LoginState};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

const ZHIPIN_HOME: &str = "https://www.zhipin.com/";
const CONFIRM_KEY: &str = "boss_login_confirmed_at";

fn candidates() -> Vec<PathBuf> {
    let mut v = vec![
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(&local).join(r"Google\Chrome\Application\chrome.exe"));
        v.push(PathBuf::from(&local).join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    v
}

/// 定位本机 Chrome/Edge：BOSS_BROWSER > 常见路径。
pub fn find_browser() -> Option<PathBuf> {
    if let Ok(env) = std::env::var("BOSS_BROWSER") {
        let p = PathBuf::from(&env);
        if p.is_file() { return Some(p); }
    }
    candidates().into_iter().find(|p| p.is_file())
}

async fn http_json(path: &str, timeout: Duration) -> Option<Value> {
    let client = reqwest::Client::builder().timeout(timeout).build().ok()?;
    client.get(format!("http://127.0.0.1:{}{}", CDP_PORT, path)).send().await.ok()?.json().await.ok()
}

async fn cdp_version() -> Option<Value> { http_json("/json/version", Duration::from_millis(600)).await }
async fn pages() -> Vec<Value> {
    http_json("/json/list", Duration::from_millis(600)).await
        .and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

/// 登录态分类（逐字对齐 browser_service.classify_login；不读 Cookie）。
pub fn classify_login(pages: &[Value]) -> (LoginState, bool) {
    let mut zhipin: Vec<(&str, &str)> = Vec::new();
    for item in pages {
        if item.get("type").and_then(|v| v.as_str()) != Some("page") { continue; }
        let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
        if url.contains("zhipin.com") {
            let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
            zhipin.push((url, title));
        }
    }
    if zhipin.is_empty() { return (LoginState::NoBossPage, false); }
    for (url, title) in &zhipin {
        if url.contains("/web/user/") || title.contains("登录") {
            return (LoginState::NotLoggedIn, true);
        }
    }
    for (url, _) in &zhipin {
        if ["/web/geek/", "/web/boss/", "/job_detail/", "/web/chat"].iter().any(|s| url.contains(s)) {
            return (LoginState::LoggedIn, true);
        }
    }
    (LoginState::Unknown, true)
}

/// 登录授权状态（不含任何 Cookie/凭据）。
pub async fn status(ctx: &AppContext) -> Result<BrowserStatus, ApiError> {
    let confirmed_at = ctx.repo.lock().unwrap().get_setting(CONFIRM_KEY, "");
    match cdp_version().await {
        Some(ver) if ver.get("webSocketDebuggerUrl").is_some() => {
            let (login_state, zhipin_open) = classify_login(&pages().await);
            Ok(BrowserStatus {
                cdp_ready: true,
                browser: ver.get("Browser").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                zhipin_open, login_state, confirmed_at,
            })
        }
        _ => Ok(BrowserStatus {
            cdp_ready: false, browser: String::new(), zhipin_open: false,
            login_state: LoginState::NoBrowser, confirmed_at,
        }),
    }
}

/// 启动/复用调试浏览器（幂等）；已就绪 already_running；否则 30s 轮询超时 ERR_BROWSER_FAILED。
pub async fn launch(ctx: &AppContext) -> Result<Value, ApiError> {
    if let Some(ver) = cdp_version().await {
        if ver.get("webSocketDebuggerUrl").is_some() {
            return Ok(serde_json::json!({
                "ok": true, "already_running": true,
                "browser": ver.get("Browser").and_then(|v| v.as_str()).unwrap_or("")
            }));
        }
    }
    let exe = find_browser().ok_or_else(|| browser_failed(
        "未找到本机 Chrome/Edge 浏览器，请先安装 Microsoft Edge 或 Google Chrome"))?;
    let profile = data::db::chrome_profile_dir();
    let _ = std::fs::create_dir_all(&profile);
    let args = vec![
        format!("--remote-debugging-port={}", CDP_PORT),
        format!("--user-data-dir={}", profile.to_string_lossy()),
        "--no-first-run".into(), "--no-default-browser-check".into(),
        "--disable-blink-features=AutomationControlled".into(),
        "--window-size=1600,1000".into(), "--window-position=40,10".into(),
        "--disable-features=Translate".into(), "--lang=zh-CN".into(),
        ZHIPIN_HOME.into(),
    ];
    std::process::Command::new(&exe).args(&args).spawn()
        .map_err(|e| browser_failed(format!("启动浏览器失败: {}", e)))?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if let Some(ver) = cdp_version().await {
            if ver.get("webSocketDebuggerUrl").is_some() {
                return Ok(serde_json::json!({
                    "ok": true, "already_running": false,
                    "browser": ver.get("Browser").and_then(|v| v.as_str()).unwrap_or("")
                }));
            }
        }
    }
    let _ = ctx;
    Err(browser_failed(format!("调试端口 {} 未就绪（浏览器启动失败或被占用）", CDP_PORT)))
}

/// 写确认时间戳（仅时间，不保存账号凭据）。
pub fn confirm_login(ctx: &AppContext) -> Result<Value, ApiError> {
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    ctx.repo.lock().unwrap().set_setting(CONFIRM_KEY, &ts)
        .map_err(|e| browser_failed(format!("confirm login: {}", e)))?;
    Ok(serde_json::json!({"ok": true, "confirmed_at": ts}))
}
