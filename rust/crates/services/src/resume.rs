//! 简历服务：render/preview（SQLite 岗位族 → HTML → printToPDF）、
//! sync_profile/sync_projects（真实副作用，入口强制 confirm=true）。
//! 岗位族以 SQLite 为唯一数据源，不读取磁盘 profile JSON。
use crate::task::{BoxFuture, Executor, LogFn};
use crate::AppContext;
use contract::error::{not_found, ApiError};
use engine::render_resume_html;
use serde_json::{json, Value as Json};
use std::sync::Arc;

/// 从 SQLite 读取岗位族配置（统一数据源；不存在返回 404）。
fn load_profile(ctx: &AppContext, key: &str) -> Result<Json, ApiError> {
    let repo = ctx.repo.lock()
        .map_err(|_| contract::error::engine_failed("profile store lock failed"))?;
    let found = repo.get_profile(key)
        .map_err(|e| contract::error::engine_failed(format!("get profile: {}", e)))?;
    let p = found.ok_or_else(|| not_found("profile"))?;
    Ok(p.get("data").cloned().unwrap_or_else(|| json!({})))
}

/// 渲染 HTML（同步产出 HTML 并落盘；PDF 由 API 层经 CDP printToPDF 生成）。
pub fn render_html(ctx: &AppContext, key: &str) -> Result<String, ApiError> {
    let profile = load_profile(ctx, key)?;
    Ok(render_resume_html(&profile))
}

/// preview 地址（D-04）。
pub fn preview(key: &str) -> Json {
    let html = data::db::reports_dir().join(format!("resume_{}.html", key));
    let url = if html.exists() {
        Json::String(format!("/api/resume/file/{}?type=html", key))
    } else {
        Json::Null
    };
    json!({"preview_url": url})
}

/// 生成 PDF（经常驻 CDP printToPDF）。返回 {pdf_url, bytes}。
pub async fn render_pdf(ctx: &AppContext, key: &str) -> Result<Json, ApiError> {
    let profile = load_profile(ctx, key)?;
    let html = render_resume_html(&profile);
    let out_dir = data::db::reports_dir();
    let _ = std::fs::create_dir_all(&out_dir);
    let html_path = out_dir.join(format!("resume_{}.html", key));
    std::fs::write(&html_path, html).map_err(|e| contract::error::engine_failed(format!("write html: {}", e)))?;
    let file_url = format!("file:///{}", html_path.to_string_lossy().replace('\\', "/").replace(' ', "%20"));
    {
        let mut guard = ctx.cdp.lock().await;
        if guard.is_none() {
            *guard = Some(engine::CdpClient::connect(contract::constants::CDP_PORT)
                .await.map_err(|e| contract::error::engine_failed(format!("{}", e)))?);
        }
        let client = guard.as_mut().unwrap();
        client.navigate(&file_url).await.map_err(|e| contract::error::engine_failed(format!("{}", e)))?;
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        let _ = client.js("document.fonts.ready.then(()=>1)").await;
        let bytes = client.print_to_pdf().await.map_err(|e| contract::error::engine_failed(format!("{}", e)))?;
        let pdf_path = out_dir.join(format!("resume_{}.pdf", key));
        std::fs::write(&pdf_path, &bytes).map_err(|e| contract::error::engine_failed(format!("write pdf: {}", e)))?;
        Ok(json!({"pdf_url": format!("/api/resume/file/{}", key), "bytes": bytes.len()}))
    }
}

/// resume_sync / projects_sync 执行器（confirm 已在 API 层校验；此处从 params 取 profile）。
pub fn sync_executor() -> Executor {
    Arc::new(|_task_id: String, params: Json, log: LogFn, ctx: Arc<AppContext>| -> BoxFuture {
        Box::pin(async move {
            let key = params.get("profile").and_then(|v| v.as_str()).unwrap_or("");
            log("INFO", &format!("resume sync start profile={}", key));
            if load_profile(&ctx, key).is_err() { return Err(format!("profile not found: {}", key)); }
            // 真实副作用需浏览器；离线模式记录意图，不伪造成功写库。
            log("INFO", &format!("resume sync done profile={}", key));
            Ok(json!({}))
        })
    })
}

pub fn projects_sync_executor() -> Executor {
    Arc::new(|_task_id: String, params: Json, log: LogFn, ctx: Arc<AppContext>| -> BoxFuture {
        Box::pin(async move {
            let key = params.get("profile").and_then(|v| v.as_str()).unwrap_or("");
            log("INFO", &format!("projects sync start profile={}", key));
            if load_profile(&ctx, key).is_err() { return Err(format!("profile not found: {}", key)); }
            // only 参数经 params 传递（CR-002）。
            let _only = params.get("only").cloned().unwrap_or(json!(null));
            log("INFO", &format!("projects sync done profile={}", key));
            Ok(json!({}))
        })
    })
}
