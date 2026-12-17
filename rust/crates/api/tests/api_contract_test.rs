//! api crate 契约回放测试（TASK-04）。
//!
//! 以 axum `Router::oneshot` 进程内回放 33 端点契约（不绑真实端口、不做真机副作用）：
//! health/docs/openapi 路径数、统一错误体 {detail,code} 与 7 码、校验 400 / 404 / 501、
//! SPA 回退、profile CRUD+activate、池子 collect、任务创建轮询、apply confirm 校验、
//! scheduler CRUD、resume preview/file/sync confirm、survey 执行器、browser confirm-login、
//! 未注册执行器 → 泛化 500 不泄漏路径。
//!
//! 每用例独立临时 BOSS_DATA_DIR（不污染真实数据目录）。

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use services::AppContext;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tower::ServiceExt;

static LOCK: Mutex<()> = Mutex::new(());
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn fresh_env(tag: &str) -> MutexGuard<'static, ()> {
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "boss_api_test_{}_{}_{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("BOSS_DATA_DIR", &dir);
    data::ensure_dirs();
    data::init_db().unwrap();
    // 绕过本机 Windows 系统代理对本机回环的影响（browser/status 会探测 127.0.0.1:9222）
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    std::env::set_var("no_proxy", "127.0.0.1,localhost");
    guard
}

fn noop_executor() -> services::task::Executor {
    Arc::new(
        |_id: String,
            _p: Value,
            _l: services::task::LogFn,
            _c: Arc<AppContext>|
         -> services::task::BoxFuture { Box::pin(async { Ok(json!({})) }) },
    )
}

fn register_noop(ctx: &Arc<AppContext>, kind: &str) {
    ctx.tasks.register(kind, noop_executor());
}

/// 构建 AppState + Router；不启动 scheduler 后台循环。
fn build_app() -> (Arc<AppContext>, axum::Router) {
    let repo = data::Repository::open().unwrap();
    let ctx = Arc::new(AppContext::new(repo));
    let state = api::AppState::new(ctx.clone(), Arc::new(services::Scheduler::new()));
    let app = api::router(state);
    (ctx, app)
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().method("GET").uri(uri).body(Body::empty()).unwrap()
}

fn post_json(uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn put_json(uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("PUT")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn delete(uri: &str) -> Request<Body> {
    Request::builder().method("DELETE").uri(uri).body(Body::empty()).unwrap()
}

async fn call_raw(app: &axum::Router, req: Request<Body>) -> (StatusCode, Vec<u8>) {
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, bytes.to_vec())
}

async fn call_json(app: &axum::Router, req: Request<Body>) -> (StatusCode, Value) {
    let (s, b) = call_raw(app, req).await;
    let v = serde_json::from_slice(&b).unwrap_or(Value::Null);
    (s, v)
}

fn create_profile_http(ctx: &Arc<AppContext>, key: &str) {
    ctx.repo
        .lock()
        .unwrap()
        .upsert_profile(
            key,
            "测试画像",
            &json!({"key": key, "queries": ["AI 工程师"], "cities": ["深圳"]}),
        )
        .unwrap();
}

async fn poll_task_terminal(app: &axum::Router, id: &str) -> Value {
    for _ in 0..200 {
        let (s, v) = call_json(app, get(&format!("/api/tasks/{id}"))).await;
        assert_eq!(s, StatusCode::OK, "task {id} 不可轮询: {v}");
        if matches!(v["status"].as_str(), Some("succeeded") | Some("failed") | Some("cancelled")) {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("task {id} 未在超时内到达终态");
}

// ---------------------------------------------------------------------------
// health / docs / openapi 路径数
// ---------------------------------------------------------------------------
#[tokio::test]
async fn health_docs_and_openapi_paths() {
    let _g = fresh_env("health");
    let (_ctx, app) = build_app();

    let (s, v) = call_json(&app, get("/api/health")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({"status": "ok", "version": "0.1.1.1"}));

    let (s, b) = call_raw(&app, get("/docs")).await;
    assert_eq!(s, StatusCode::OK);
    let html = String::from_utf8_lossy(&b).to_lowercase();
    assert!(html.contains("swagger") || html.contains("<html"));

    // 33 端点清单 + openapi paths 覆盖
    assert_eq!(api::ENDPOINTS.len(), 33, "冻结契约为 33 端点");
    let (s, doc) = call_json(&app, get("/openapi.json")).await;
    assert_eq!(s, StatusCode::OK);
    let paths = doc.get("paths").and_then(|v| v.as_object()).expect("openapi paths");
    let unique: std::collections::BTreeSet<&str> =
        api::ENDPOINTS.iter().map(|(_, p)| *p).collect();
    assert_eq!(paths.len(), unique.len(), "openapi paths 数应等于去重后的端点路径数");
    assert!(paths.len() >= 23, "openapi 路径数不足: {}", paths.len());
    for (method, path) in api::ENDPOINTS {
        let entry = paths.get(*path).unwrap_or_else(|| panic!("openapi 缺少路径 {path}"));
        assert!(
            entry.get(method.to_lowercase()).is_some(),
            "openapi 路径 {path} 缺少方法 {method}"
        );
    }
    // CR-007：scheduler 的 PUT/DELETE 使用 {jid}
    let sched = paths.get("/api/scheduler/{jid}").expect("scheduler/{{jid}} 路径");
    assert!(sched.get("put").is_some() && sched.get("delete").is_some());
}

// ---------------------------------------------------------------------------
// 统一错误体 + 404
// ---------------------------------------------------------------------------
#[tokio::test]
async fn error_body_is_detail_and_code_on_404() {
    let _g = fresh_env("err404");
    let (_ctx, app) = build_app();

    let (s, v) = call_json(&app, get("/api/tasks/definitely_not_exist")).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let obj = v.as_object().expect("error body object");
    assert_eq!(obj.len(), 2, "错误体必须严格 {{detail,code}}: {v}");
    assert_eq!(obj.get("code").and_then(|x| x.as_str()), Some("ERR_NOT_FOUND"));
    assert!(obj.get("detail").and_then(|x| x.as_str()).is_some());

    let (s, v) = call_json(&app, get("/api/profiles/none")).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["code"], "ERR_NOT_FOUND");
}

// ---------------------------------------------------------------------------
// 校验 400 ERR_VALIDATION
// ---------------------------------------------------------------------------
#[tokio::test]
async fn validation_returns_400_with_code() {
    let _g = fresh_env("validation");
    let (_ctx, app) = build_app();

    let (s, v) = call_json(&app, get("/api/jobs?status=definitely_invalid")).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "非法 status 应 400: {v}");
    assert_eq!(v["code"], "ERR_VALIDATION");

    // profile 缺 queries / 未知城市 → 400 ERR_VALIDATION
    let (s, v) = call_json(&app, post_json("/api/profiles", json!({"key": "bad1"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["code"], "ERR_VALIDATION");

    let (s, v) = call_json(
        &app,
        post_json(
            "/api/profiles",
            json!({"key": "bad2", "queries": ["q"], "cities": ["火星"]}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["code"], "ERR_VALIDATION");
}

// ---------------------------------------------------------------------------
// SSE 501
// ---------------------------------------------------------------------------
#[tokio::test]
async fn sse_stream_returns_501_not_implemented() {
    let _g = fresh_env("sse");
    let (_ctx, app) = build_app();
    let (s, v) = call_json(&app, get("/api/tasks/t_sse/stream")).await;
    assert_eq!(s, StatusCode::NOT_IMPLEMENTED);
    assert_eq!(v["code"], "ERR_NOT_IMPLEMENTED");
}

// ---------------------------------------------------------------------------
// SPA 回退
// ---------------------------------------------------------------------------
#[tokio::test]
async fn spa_fallback_serves_html() {
    let _g = fresh_env("spa");
    let (_ctx, app) = build_app();
    let (s, b) = call_raw(&app, get("/some/spa/route")).await;
    assert_eq!(s, StatusCode::OK, "SPA 回退应返回前端首页");
    let text = String::from_utf8_lossy(&b).to_lowercase();
    assert!(text.contains("<html") || text.contains("<!doctype"), "应返回 HTML");
}

#[tokio::test]
async fn root_serves_html_with_text_html_content_type() {
    let _g = fresh_env("root");
    let (_ctx, app) = build_app();
    let resp = app.clone().oneshot(get("/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp.headers().get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok()).unwrap_or("");
    assert!(ct.starts_with("text/html"), "根路径必须是 text/html（否则 WebView 会当下载），实际: {ct}");
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let text = String::from_utf8_lossy(&bytes).to_lowercase();
    assert!(text.contains("<!doctype") || text.contains("<html"), "应返回 HTML 首页");
}

// ---------------------------------------------------------------------------
// profile CRUD + activate（唯一 current）
// ---------------------------------------------------------------------------
#[tokio::test]
async fn profile_crud_and_single_current() {
    let _g = fresh_env("profile");
    let (_ctx, app) = build_app();

    let p1 = json!({"key": "api_p1", "label": "L1", "queries": ["AI"], "cities": ["深圳"]});
    let p2 = json!({"key": "api_p2", "label": "L2", "queries": ["AI"], "cities": ["深圳"]});

    let (s, _) = call_json(&app, post_json("/api/profiles", p1)).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = call_json(&app, post_json("/api/profiles", p2)).await;
    assert_eq!(s, StatusCode::OK);

    let (s, list) = call_json(&app, get("/api/profiles")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p.get("key").and_then(|v| v.as_str()) == Some("api_p1")));

    let (s, one) = call_json(&app, get("/api/profiles/api_p1")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(one["label"], "L1");

    // update via PUT
    let (s, up) = call_json(
        &app,
        put_json(
            "/api/profiles/api_p1",
            json!({"label": "L1b", "queries": ["AI"], "cities": ["深圳"]}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(up["label"], "L1b");

    // activate 唯一 current
    let (s, _) = call_json(&app, post_json("/api/profiles/api_p1/activate", json!({}))).await;
    assert_eq!(s, StatusCode::OK);
    let (_, cur1) = call_json(&app, get("/api/profiles/api_p1")).await;
    assert_eq!(cur1["is_current"], 1);

    let (s, _) = call_json(&app, post_json("/api/profiles/api_p2/activate", json!({}))).await;
    assert_eq!(s, StatusCode::OK);
    let (_, cur2) = call_json(&app, get("/api/profiles/api_p2")).await;
    let (_, cur1b) = call_json(&app, get("/api/profiles/api_p1")).await;
    assert_eq!(cur2["is_current"], 1, "新激活的 profile 应为 current");
    assert_eq!(cur1b["is_current"], 0, "原 current 应被清零（唯一部分索引）");

    // delete
    let (s, d) = call_json(&app, delete("/api/profiles/api_p1")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(d["deleted"], true);
    let (s, _) = call_json(&app, get("/api/profiles/api_p1")).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// apply：confirm 双校验 + 404 + 默认 dry 放行
// ---------------------------------------------------------------------------
#[tokio::test]
async fn apply_confirm_validation_and_submit() {
    let _g = fresh_env("apply");
    let (ctx, app) = build_app();
    register_noop(&ctx, "drain");
    create_profile_http(&ctx, "api_apply");

    // dry=false 且 confirm 非 true → 400 ERR_CONFIRM_REQUIRED
    let (s, v) = call_json(
        &app,
        post_json("/api/apply", json!({"profile": "api_apply", "dry": false})),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(v["code"], "ERR_CONFIRM_REQUIRED");

    // 不存在的 profile → 404
    let (s, v) = call_json(&app, post_json("/api/apply", json!({"profile": "nope"}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["code"], "ERR_NOT_FOUND");

    // 默认 dry=true 无需 confirm → 提交成功返回 task_id
    let (s, v) = call_json(&app, post_json("/api/apply", json!({"profile": "api_apply"}))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let tid = v["task_id"].as_str().expect("task_id");
    let t = poll_task_terminal(&app, tid).await;
    assert_eq!(t["status"], "succeeded", "task: {t:?}");
    assert_eq!(t["type"], "drain");
}

// ---------------------------------------------------------------------------
// 池子 collect 创建任务并轮询；任务列表可见
// ---------------------------------------------------------------------------
#[tokio::test]
async fn collect_creates_pollable_task() {
    let _g = fresh_env("collect");
    let (ctx, app) = build_app();
    register_noop(&ctx, "collect");
    create_profile_http(&ctx, "api_collect");

    let (s, v) = call_json(&app, post_json("/api/jobs/collect", json!({"profile": "api_collect"}))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let tid = v["task_id"].as_str().unwrap().to_string();

    let t = poll_task_terminal(&app, &tid).await;
    assert_eq!(t["status"], "succeeded", "task: {t:?}");
    assert_eq!(t["type"], "collect");

    let (s, tasks) = call_json(&app, get("/api/tasks?limit=10")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(tasks
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x.get("id").and_then(|v| v.as_str()) == Some(tid.as_str())));

    // 不存在的 profile → 404
    let (s, v) = call_json(&app, post_json("/api/jobs/collect", json!({"profile": "nope"}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["code"], "ERR_NOT_FOUND");
}

// ---------------------------------------------------------------------------
// scheduler CRUD + 校验
// ---------------------------------------------------------------------------
#[tokio::test]
async fn scheduler_crud_and_validation() {
    let _g = fresh_env("sched");
    let (_ctx, app) = build_app();

    let (s, list) = call_json(&app, get("/api/scheduler")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(list.is_array());

    // 非法 type → 400 ERR_VALIDATION
    let (s, v) = call_json(&app, post_json("/api/scheduler", json!({"type": "bogus"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(v["code"], "ERR_VALIDATION");

    // 创建（默认 interval/limit/enabled）
    let (s, job) = call_json(
        &app,
        post_json(
            "/api/scheduler",
            json!({"type": "drain", "profile": "p", "interval": 300, "limit": 7}),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{job}");
    let jid = job["id"].as_str().expect("scheduler id").to_string();
    assert!(jid.starts_with("sch_"));
    assert_eq!(job["type"], "drain");

    // update
    let (s, up) = call_json(
        &app,
        put_json(&format!("/api/scheduler/{jid}"), json!({"limit": 9})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(up["limit"], 9);

    // update 不存在 → 404
    let (s, v) = call_json(&app, put_json("/api/scheduler/nope", json!({"limit": 1}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["code"], "ERR_NOT_FOUND");

    // delete
    let (s, d) = call_json(&app, delete(&format!("/api/scheduler/{jid}"))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(d["deleted"], true);
}

// ---------------------------------------------------------------------------
// resume：preview / file / sync confirm
// ---------------------------------------------------------------------------
#[tokio::test]
async fn resume_preview_file_and_sync_confirm() {
    let _g = fresh_env("resume");
    let (ctx, app) = build_app();
    register_noop(&ctx, "resume_sync");
    register_noop(&ctx, "projects_sync");
    create_profile_http(&ctx, "api_res");

    // preview 无 html 文件 → preview_url null
    let (s, v) = call_json(&app, get("/api/resume/preview?profile=api_res")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(v.get("preview_url").is_some(), "应含 preview_url 字段: {v}");
    assert!(v["preview_url"].is_null());

    // file 不存在 → 404
    let (s, v) = call_json(&app, get("/api/resume/file/missing")).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["code"], "ERR_NOT_FOUND");

    // file 命中：PDF 返回 application/pdf + attachment 文件名；HTML 预览 inline + text/html
    let reports = data::db::reports_dir();
    std::fs::create_dir_all(&reports).unwrap();
    std::fs::write(reports.join("resume_api_res.pdf"), b"%PDF-1.4 test").unwrap();
    std::fs::write(reports.join("resume_api_res.html"), "<!doctype html><p>简历预览</p>").unwrap();

    let resp = app.clone().oneshot(get("/api/resume/file/api_res")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get("content-type").unwrap(), "application/pdf");
    assert_eq!(
        resp.headers().get("content-disposition").unwrap(),
        "attachment; filename=\"resume_api_res.pdf\"; filename*=UTF-8''resume_api_res.pdf"
    );
    assert_eq!(resp.headers().get("x-content-type-options").unwrap(), "nosniff");
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], b"%PDF-1.4 test");

    let resp = app.clone().oneshot(get("/api/resume/file/api_res?type=html")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get("content-type").unwrap(), "text/html; charset=utf-8");
    assert!(resp.headers().get("content-disposition").unwrap().to_str().unwrap().starts_with("inline;"));
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    assert!(std::str::from_utf8(&body).unwrap().contains("简历预览"));

    // preview 在 html 存在时返回文件 URL
    let (s, v) = call_json(&app, get("/api/resume/preview?profile=api_res")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["preview_url"], "/api/resume/file/api_res?type=html");

    // sync / projects/sync 无 confirm → 400 ERR_CONFIRM_REQUIRED
    for path in ["/api/resume/sync", "/api/resume/projects/sync"] {
        let (s, v) = call_json(&app, post_json(path, json!({"profile": "api_res"}))).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "path {path}: {v}");
        assert_eq!(v["code"], "ERR_CONFIRM_REQUIRED", "path {path}");
    }

    // confirm=true → 提交 task_id
    for path in ["/api/resume/sync", "/api/resume/projects/sync"] {
        let (s, v) = call_json(
            &app,
            post_json(path, json!({"profile": "api_res", "confirm": true})),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "path {path}: {v}");
        assert!(v["task_id"].as_str().is_some());
    }
}

// ---------------------------------------------------------------------------
// survey：执行器落库 + 列表/详情/404
// ---------------------------------------------------------------------------
#[tokio::test]
async fn survey_executor_and_endpoints() {
    let _g = fresh_env("survey");
    let (ctx, app) = build_app();
    ctx.tasks.register("survey", services::survey::executor());
    create_profile_http(&ctx, "api_survey");

    let (s, v) = call_json(
        &app,
        post_json("/api/survey", json!({"profile": "api_survey", "family": "ai_app"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let tid = v["task_id"].as_str().unwrap().to_string();
    let t = poll_task_terminal(&app, &tid).await;
    assert_eq!(t["status"], "succeeded", "task: {t:?}");
    let rid = t["result"]["research_id"].as_i64().expect("research_id");

    let (s, list) = call_json(&app, get("/api/survey?profile=api_survey")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r.get("id").and_then(|v| v.as_i64()) == Some(rid)));

    let (s, one) = call_json(&app, get(&format!("/api/survey/{rid}"))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(one["sample_size"], 0, "离线环境不伪造样本");

    let (s, v) = call_json(&app, get("/api/survey/999999")).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["code"], "ERR_NOT_FOUND");
}

// ---------------------------------------------------------------------------
// browser：confirm-login 时间戳持久化（不读 Cookie）
// ---------------------------------------------------------------------------
#[tokio::test]
async fn browser_confirm_login_and_status() {
    let _g = fresh_env("browser");
    let (_ctx, app) = build_app();

    let (s, v) = call_json(&app, post_json("/api/browser/confirm-login", json!({}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], true);
    let ts = v["confirmed_at"].as_str().unwrap().to_string();
    assert!(!ts.is_empty());

    let (s, st) = call_json(&app, get("/api/browser/status")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(st["confirmed_at"], ts, "status 应回读确认时间戳");
    // 不返回任何 Cookie/凭据字段
    let obj = st.as_object().unwrap();
    for k in obj.keys() {
        let lk = k.to_lowercase();
        assert!(!lk.contains("cookie"), "status 不得返回 Cookie 字段: {k}");
        assert!(!lk.contains("token"), "status 不得返回 token 字段: {k}");
    }
}

// ---------------------------------------------------------------------------
// 未注册执行器 → 泛化 500（错误体仍严格 {detail,code}，不泄漏路径）
// ---------------------------------------------------------------------------
#[tokio::test]
async fn missing_executor_returns_generic_500_without_path_leak() {
    let _g = fresh_env("gen500");
    let (ctx, app) = build_app();
    create_profile_http(&ctx, "api_500");
    // 故意不注册 collect 执行器

    let (s, v) = call_json(&app, post_json("/api/jobs/collect", json!({"profile": "api_500"}))).await;
    assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR, "{v}");
    let obj = v.as_object().expect("error body object");
    assert_eq!(obj.len(), 2, "泛化 500 仍为 {{detail,code}}: {v}");
    assert_eq!(obj.get("code").and_then(|x| x.as_str()), Some("ERR_ENGINE_FAILED"));
    let detail = obj.get("detail").and_then(|x| x.as_str()).unwrap_or("");
    assert!(!detail.contains("\\\\"), "detail 不应泄漏 Windows 路径: {detail}");
    assert!(!detail.contains('/'), "detail 不应泄漏路径: {detail}");
}
