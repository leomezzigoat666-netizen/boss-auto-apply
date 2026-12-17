//! 路由注册：33 端点（10 组，全部 /api 前缀）+ /docs /openapi.json + SPA 回退。
//! 路径/方法与 tech-design §3.3.4 表及前端 client.ts 一致。
//! 采用纯 axum 手动注册（确定性），OpenAPI 用 utoipa derive(components) + 手动 paths 聚合。
use utoipa::OpenApi;

use crate::handlers::{apply, browser, jobs, logs, profiles, resume, scheduler, survey, system, tasks};
use crate::state::AppState;

#[derive(OpenApi)]
#[openapi(
    components(schemas(
        contract::error::ApiError, contract::error::ErrorCode,
        contract::models::TaskStatus, contract::models::LoginState,
        contract::models::ApplyRequest, contract::models::TaskCreated,
        contract::models::BrowserStatus, contract::models::Job, contract::models::JobStats,
    )),
    info(title = "Boss 自动投递工作站 API", version = "0.1.1.1")
)]
struct ApiDoc;

/// 33 端点路径清单（方法与路径，冻结契约 §3.3.4）。
pub const ENDPOINTS: &[(&str, &str)] = &[
    ("GET", "/api/health"),
    ("GET", "/api/profiles"),
    ("POST", "/api/profiles"),
    ("GET", "/api/profiles/{key}"),
    ("PUT", "/api/profiles/{key}"),
    ("DELETE", "/api/profiles/{key}"),
    ("POST", "/api/profiles/{key}/activate"),
    ("GET", "/api/jobs"),
    ("GET", "/api/jobs/stats"),
    ("POST", "/api/jobs/collect"),
    ("POST", "/api/apply"),
    ("GET", "/api/tasks"),
    ("GET", "/api/tasks/{id}"),
    ("POST", "/api/tasks/{id}/cancel"),
    ("GET", "/api/tasks/{id}/stream"),
    ("GET", "/api/logs"),
    ("POST", "/api/resume/render"),
    ("GET", "/api/resume/preview"),
    ("GET", "/api/resume/file/{profile}"),
    ("POST", "/api/resume/sync"),
    ("POST", "/api/resume/projects/sync"),
    ("POST", "/api/survey"),
    ("GET", "/api/survey"),
    ("GET", "/api/survey/{id}"),
    ("GET", "/api/scheduler"),
    ("POST", "/api/scheduler"),
    ("PUT", "/api/scheduler/{jid}"),
    ("DELETE", "/api/scheduler/{jid}"),
    ("GET", "/api/browser/status"),
    ("POST", "/api/browser/launch"),
    ("POST", "/api/browser/confirm-login"),
    ("GET", "/docs"),
    ("GET", "/openapi.json"),
];

/// /openapi.json：utoipa derive 组件 + 从 ENDPOINTS 聚合的 paths（≥23）。
pub async fn openapi_json() -> axum::Json<serde_json::Value> {
    let mut doc = serde_json::to_value(ApiDoc::openapi()).unwrap_or_else(|_| serde_json::json!({}));
    let mut paths = serde_json::Map::new();
    for (method, path) in ENDPOINTS {
        let entry = paths.entry(path.to_string()).or_insert_with(|| serde_json::json!({}));
        if let Some(obj) = entry.as_object_mut() {
            let op = serde_json::json!({
                "operationId": format!("{}_{}", method.to_lowercase(), path.trim_matches('/').replace(['/', '{', '}'], "_")),
                "responses": {"200": {"description": "OK"}}
            });
            obj.insert(method.to_lowercase(), op);
        }
    }
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("paths".into(), serde_json::Value::Object(paths));
    }
    axum::Json(doc)
}

/// /docs：Swagger UI（CDN），加载 /openapi.json。
pub async fn docs() -> axum::response::Html<&'static str> {
    axum::response::Html(r#"<!DOCTYPE html><html><head><title>API Docs</title>
<link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css"></head>
<body><div id="swagger-ui"></div>
<script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js"></script>
<script>window.onload=()=>SwaggerUIBundle({url:'/openapi.json',dom_id:'#swagger-ui'});</script>
</body></html>"#)
}

/// 构建 33 端点路由（10 组，全部 /api 前缀）+ 文档 + SPA 回退。
pub fn router(state: AppState) -> axum::Router {
    use axum::routing::{get, post, put};
    let api = axum::Router::new()
        .route("/health", get(system::health))
        .route("/profiles", get(profiles::list).post(profiles::create))
        .route("/profiles/:key", get(profiles::get).put(profiles::update).delete(profiles::delete))
        .route("/profiles/:key/activate", post(profiles::activate))
        .route("/jobs", get(jobs::list))
        .route("/jobs/stats", get(jobs::stats))
        .route("/jobs/collect", post(jobs::collect))
        .route("/apply", post(apply::apply))
        .route("/tasks", get(tasks::list))
        .route("/tasks/:id", get(tasks::get))
        .route("/tasks/:id/cancel", post(tasks::cancel))
        .route("/tasks/:id/stream", get(tasks::stream))
        .route("/logs", get(logs::logs))
        .route("/resume/render", post(resume::render))
        .route("/resume/preview", get(resume::preview))
        .route("/resume/file/:profile", get(resume::file))
        .route("/resume/sync", post(resume::sync))
        .route("/resume/projects/sync", post(resume::projects_sync))
        .route("/survey", post(survey::run).get(survey::list))
        .route("/survey/:id", get(survey::get))
        .route("/scheduler", get(scheduler::list).post(scheduler::create))
        .route("/scheduler/:jid", put(scheduler::update).delete(scheduler::delete))
        .route("/browser/status", get(browser::status))
        .route("/browser/launch", post(browser::launch))
        .route("/browser/confirm-login", post(browser::confirm_login));

    axum::Router::new()
        .nest("/api", api)
        .route("/openapi.json", get(openapi_json))
        .route("/docs", get(docs))
        .fallback(crate::static_files::serve)
        .with_state(state)
}
