//! services crate 集成测试（TASK-04）。
//!
//! 覆盖 TASK-04 必测回归：
//! - CR-002：dry-run 不计 failed / 不触发连续 4 次中止 / 不写 records / 不改 jobs.status。
//! - CR-003：话术每轮写 used_greetings、内存 used 同步（同 JD 连续换话术）、批次末 trim 到 500。
//! - 红线：连续 4 次失败中止；非 dry 成功路径单事务落库（records + jobs.status=done）。
//! - 调度：scheduler 只 submit 且定时 drain 恒 dry=true；register 幂等；失败任务落 failed。
//! - browser：classify_login 5 态、find_browser env 覆盖、confirm_login 仅存时间戳。
//!
//! 假 9222 为本地 loopback mock（mock CDP WS + /json/list），绝不连真实 9222 / 真实 Boss。

use contract::models::LoginState;
use data::Repository;
use engine::CdpClient;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use services::AppContext;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

// ---------------------------------------------------------------------------
// 隔离环境（每用例独立 BOSS_DATA_DIR + 串行锁，避免 env 竞争/污染真实数据目录）
// ---------------------------------------------------------------------------
static LOCK: Mutex<()> = Mutex::new(());
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn fresh_env(tag: &str) -> MutexGuard<'static, ()> {
    let guard = lock();
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "boss_services_test_{}_{}_{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("BOSS_DATA_DIR", &dir);
    data::ensure_dirs();
    data::init_db().unwrap();
    guard
}

fn ensure_no_proxy() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
        std::env::set_var("no_proxy", "127.0.0.1,localhost");
    });
}

// ---------------------------------------------------------------------------
// 假 9222（mock CDP WS + /json/list）
// ---------------------------------------------------------------------------
#[derive(Clone, Copy)]
enum OpenJob {
    Ok,
    Closed,
}

struct MockState {
    open_job: OpenJob,
    jd: String,
    last_text: Mutex<String>,
}

impl MockState {
    fn new(open_job: OpenJob, jd: &str) -> Self {
        Self {
            open_job,
            jd: jd.to_string(),
            last_text: Mutex::new(String::new()),
        }
    }
}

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

fn eval_result_value(expr: &str, st: &MockState) -> Value {
    if expr.contains("job-banner") {
        let (closed, btn) = match st.open_job {
            OpenJob::Ok => (false, true),
            OpenJob::Closed => (true, true),
        };
        return str_val(
            &json!({
                "title": "测试岗位",
                "jd": st.jd,
                "closed": closed,
                "btn": btn,
                "friend": null
            })
            .to_string(),
        );
    }
    if expr.contains("greet-pop") {
        return bool_val(false);
    }
    if expr.contains("location.href") {
        return str_val("https://www.zhipin.com/web/geek/chat?ka=1");
    }
    if expr.contains("btn-startchat") && expr.contains("click") {
        return str_val("ok");
    }
    if expr.contains("item-myself") {
        return str_val(&st.last_text.lock().unwrap());
    }
    if expr.contains("innerHTML") {
        return str_val("0");
    }
    if expr.contains(".chat-input") && expr.contains("innerText") && !is_wrapped(expr) {
        return str_val(&st.last_text.lock().unwrap());
    }
    if expr.contains(".chat-input") {
        return if is_wrapped(expr) { bool_val(true) } else { obj_val() };
    }
    if expr.contains("btn-send") && expr.contains("className") {
        return str_val("ready");
    }
    if expr.contains("clicked") {
        return str_val("clicked");
    }
    if expr.contains("job-sec-text") || expr.contains("job-detail-section") {
        return bool_val(true);
    }
    Value::Null
}

async fn serve_ws<S>(
    ws: tokio_tungstenite::WebSocketStream<S>,
    port: u16,
    st: Arc<MockState>,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut write, mut read) = ws.split();
    while let Some(msg) = read.next().await {
        match msg {
            Ok(Message::Text(txt)) => {
                let req: Value = serde_json::from_str(&txt).unwrap_or(Value::Null);
                let id = req.get("id").cloned().unwrap_or(json!(0));
                let method = req
                    .get("method")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let params = req.get("params").cloned().unwrap_or(json!({}));
                let resp = if method == "Runtime.evaluate" {
                    let expr = params.get("expression").and_then(|v| v.as_str()).unwrap_or("");
                    json!({ "id": id, "result": { "result": eval_result_value(expr, &st) } })
                } else {
                    if method == "Input.insertText" {
                        if let Some(t) = params.get("text").and_then(|v| v.as_str()) {
                            *st.last_text.lock().unwrap() = t.to_string();
                        }
                    }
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
    let _ = port;
}

async fn handle_conn(
    stream: tokio::net::TcpStream,
    port: u16,
    st: Arc<MockState>,
) {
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
            serve_ws(ws, port, st).await;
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

async fn spawn_fake_cdp(st: MockState) -> u16 {
    ensure_no_proxy();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind fake cdp");
    let port = listener.local_addr().unwrap().port();
    let st = Arc::new(st);
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else { break };
            let st = st.clone();
            tokio::spawn(async move {
                handle_conn(stream, port, st).await;
            });
        }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    port
}

async fn attach_cdp(ctx: &Arc<AppContext>, port: u16) {
    let client = CdpClient::connect(port).await.expect("connect fake cdp");
    let mut g = ctx.cdp.lock().await;
    *g = Some(client);
}

// ---------------------------------------------------------------------------
// 执行器与任务辅助
// ---------------------------------------------------------------------------
async fn run_apply_executor(ctx: Arc<AppContext>, params: Value) -> Value {
    let exec = services::apply::executor();
    let log: services::task::LogFn = Arc::new(|_: &str, _: &str| {});
    let fut = exec("test-task".to_string(), params, log, ctx);
    fut.await.expect("apply executor should return Ok")
}

fn noop_executor() -> services::task::Executor {
    Arc::new(
        |_id: String, _p: Value, _l: services::task::LogFn, _c: Arc<AppContext>| -> services::task::BoxFuture {
            Box::pin(async { Ok(json!({})) })
        },
    )
}

fn make_profile(repo: &Repository, key: &str) {
    repo.upsert_profile(
        key,
        "测试画像",
        &json!({"key": key, "queries": ["AI 工程师"], "cities": ["深圳"]}),
    )
    .unwrap();
}

fn add_pending_job(repo: &Repository, key: &str, company: &str, title: &str) {
    repo.upsert_job(
        key,
        company,
        title,
        "深圳·南山",
        "https://www.zhipin.com/job_detail/x.html",
        "深圳",
        "pending",
        "",
        "",
    )
    .unwrap();
}

/// 轮询任务直到终态（succeeded / failed / cancelled）。
async fn wait_terminal(ctx: &Arc<AppContext>, tid: &str) -> Value {
    for _ in 0..200 {
        if let Some(t) = ctx.repo.lock().unwrap().get_task(tid).unwrap() {
            let s = t.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(s, "succeeded" | "failed" | "cancelled") {
                return t;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let last = ctx.repo.lock().unwrap().get_task(tid).unwrap();
    panic!("task {tid} 未在超时内到达终态: {last:?}");
}

// ---------------------------------------------------------------------------
// CR-002：dry-run 不计失败、不触发连续 4 次中止、不写 records、不改 jobs.status
// ---------------------------------------------------------------------------
#[tokio::test]
async fn cr002_dry_run_no_fail_abort_or_db_writes() {
    let _g = fresh_env("cr002");
    let port = spawn_fake_cdp(MockState::new(OpenJob::Ok, "python sql redis")).await;
    let repo = Repository::open().unwrap();
    let key = "cr002";
    make_profile(&repo, key);
    for i in 0..5 {
        add_pending_job(&repo, key, &format!("公司{i}"), &format!("岗位{i}"));
    }
    let ctx = Arc::new(AppContext::new(repo));
    attach_cdp(&ctx, port).await;

    let res = run_apply_executor(
        ctx.clone(),
        json!({"profile": key, "dry": true, "limit": 12}),
    )
    .await;

    assert_eq!(res["sent"], 0);
    assert_eq!(res["failed"], 0, "dry-run 不得累计 failed (CR-002)");
    assert_eq!(res["aborted"], false, "dry-run 不得触发连续 4 次中止 (CR-002)");
    let items = res["items"].as_array().unwrap();
    assert_eq!(items.len(), 5, "dry-run 应处理完全部待投岗位，而非提前 break");
    assert_eq!(items[0]["dry"], true);
    assert_eq!(items[0]["ok"], false, "dry 结果不算成功");

    // dry 不写 records
    let conn = rusqlite::Connection::open(data::db::db_path()).unwrap();
    let rec_cnt: i64 = conn
        .query_row("SELECT COUNT(*) FROM records", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rec_cnt, 0, "dry-run 不得写 records");

    // dry 不改 jobs.status（仍全部 pending）
    let jobs = ctx.repo.lock().unwrap().list_jobs(Some(key), None, 100, 0).unwrap();
    for j in jobs.as_array().unwrap() {
        assert_eq!(
            j.get("status").and_then(|v| v.as_str()),
            Some("pending"),
            "dry-run 不得修改 jobs.status"
        );
    }
}

// ---------------------------------------------------------------------------
// CR-003：话术逐轮落库 + 内存 used 同步（同 JD 连续换话术）
// ---------------------------------------------------------------------------
#[tokio::test]
async fn cr003_greeting_persisted_and_dedup_in_memory() {
    let _g = fresh_env("cr003a");
    let port = spawn_fake_cdp(MockState::new(OpenJob::Ok, "python sql redis")).await;
    let repo = Repository::open().unwrap();
    let key = "cr003a";
    make_profile(&repo, key);
    add_pending_job(&repo, key, "C1", "岗位甲");
    add_pending_job(&repo, key, "C2", "岗位乙");
    let ctx = Arc::new(AppContext::new(repo));
    attach_cdp(&ctx, port).await;

    let res = run_apply_executor(
        ctx.clone(),
        json!({"profile": key, "dry": true, "limit": 12}),
    )
    .await;

    let items = res["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let r0 = items[0]["result"].as_str().unwrap().to_string();
    let r1 = items[1]["result"].as_str().unwrap().to_string();
    assert!(r0.starts_with("dry:"), "dry 结果串应带 dry: 前缀: {r0}");
    assert!(r1.starts_with("dry:"));
    assert_ne!(
        r0, r1,
        "同一 JD 连续两轮必须切换话术（内存 used 同步，CR-003）"
    );

    // 逐轮写 used_greetings 落库
    let greetings = ctx.repo.lock().unwrap().load_greetings();
    let g0 = r0.trim_start_matches("dry:").to_string();
    let g1 = r1.trim_start_matches("dry:").to_string();
    assert!(
        greetings.contains(&g0) && greetings.contains(&g1),
        "生成的话术应逐轮写入 used_greetings: {greetings:?}"
    );
}

// ---------------------------------------------------------------------------
// CR-003：批次末 trim used_greetings 到 500
// ---------------------------------------------------------------------------
#[tokio::test]
async fn cr003_batch_end_trims_greetings_to_500() {
    let _g = fresh_env("cr003b");
    let port = spawn_fake_cdp(MockState::new(OpenJob::Ok, "python sql redis")).await;
    let repo = Repository::open().unwrap();
    for i in 0..600 {
        repo.add_greeting(&format!("pre_greet_{i}"));
    }
    assert_eq!(repo.load_greetings().len(), 600);

    let key = "cr003b";
    make_profile(&repo, key);
    add_pending_job(&repo, key, "C1", "岗位甲");
    let ctx = Arc::new(AppContext::new(repo));
    attach_cdp(&ctx, port).await;

    let res = run_apply_executor(
        ctx.clone(),
        json!({"profile": key, "dry": true, "limit": 12}),
    )
    .await;
    assert_eq!(res["items"].as_array().unwrap().len(), 1);

    let cnt = ctx.repo.lock().unwrap().load_greetings().len();
    assert!(cnt <= 500, "批次末应 trim 到 500 条，实际 {cnt}");
    assert!(cnt >= 1);
}

// ---------------------------------------------------------------------------
// 非 dry 成功路径：send_text(sent) → 单事务写 records + jobs.status=done
// ---------------------------------------------------------------------------
#[tokio::test]
async fn real_send_success_writes_record_and_marks_done() {
    let _g = fresh_env("realsend");
    let port = spawn_fake_cdp(MockState::new(OpenJob::Ok, "python sql redis")).await;
    let repo = Repository::open().unwrap();
    let key = "realsend";
    make_profile(&repo, key);
    add_pending_job(&repo, key, "字节", "AI工程师");
    let ctx = Arc::new(AppContext::new(repo));
    attach_cdp(&ctx, port).await;

    let res = run_apply_executor(
        ctx.clone(),
        json!({"profile": key, "dry": false, "confirm": true, "limit": 12}),
    )
    .await;

    assert_eq!(res["sent"], 1, "sent 判据应为 startswith('sent')");
    assert_eq!(res["failed"], 0);
    assert_eq!(res["aborted"], false);
    let items = res["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["ok"], true);
    let result_str = items[0]["result"].as_str().unwrap();
    assert!(result_str.starts_with("sent"), "成功结果串应为 sent*: {result_str}");

    // 事务落库
    let conn = rusqlite::Connection::open(data::db::db_path()).unwrap();
    let rec_cnt: i64 = conn
        .query_row("SELECT COUNT(*) FROM records WHERE ok=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rec_cnt, 1, "成功投递应在 records 落 1 条 ok=1");
    let jobs = ctx.repo.lock().unwrap().list_jobs(Some(key), None, 100, 0).unwrap();
    assert_eq!(
        jobs.as_array().unwrap()[0].get("status").and_then(|v| v.as_str()),
        Some("done"),
        "成功投递应把 jobs.status 置 done"
    );
    let done = ctx.repo.lock().unwrap().get_done_keys(Some(key)).unwrap();
    assert!(done.contains(&("字节".to_string(), "AI工程师".to_string())));
}

// ---------------------------------------------------------------------------
// 红线：连续 MAX_CONSECUTIVE_FAILS(4) 次失败立即中止
// ---------------------------------------------------------------------------
#[tokio::test]
async fn four_consecutive_fails_abort() {
    let _g = fresh_env("abort");
    let port = spawn_fake_cdp(MockState::new(OpenJob::Closed, "python sql redis")).await;
    let repo = Repository::open().unwrap();
    let key = "abort";
    make_profile(&repo, key);
    for i in 0..5 {
        add_pending_job(&repo, key, &format!("公司{i}"), &format!("岗位{i}"));
    }
    let ctx = Arc::new(AppContext::new(repo));
    attach_cdp(&ctx, port).await;

    let res = run_apply_executor(
        ctx.clone(),
        json!({"profile": key, "dry": false, "confirm": true, "limit": 12}),
    )
    .await;

    assert_eq!(res["aborted"], true, "连续 4 次失败必须中止");
    assert_eq!(res["failed"], 4, "终止时连续失败计数应为 4");
    assert_eq!(res["sent"], 0);
    assert_eq!(
        res["items"].as_array().unwrap().len(),
        4,
        "第 4 次失败后应立即 break，不应继续处理第 5 条"
    );
}

// ---------------------------------------------------------------------------
// 调度：只 submit 且定时 drain 恒 dry=true
// ---------------------------------------------------------------------------
#[tokio::test]
async fn scheduler_submits_drain_with_dry_true() {
    let _g = fresh_env("sched");
    let repo = Repository::open().unwrap();
    let key = "sched";
    make_profile(&repo, key);
    let ctx = Arc::new(AppContext::new(repo));
    ctx.tasks.register("drain", noop_executor());

    let sched = services::Scheduler::new();
    let job = sched
        .create(
            &ctx,
            &json!({"type": "drain", "profile": key, "interval": 300, "limit": 7}),
        )
        .unwrap();
    assert_eq!(job["type"], "drain");
    assert!(job["id"].as_str().unwrap().starts_with("sch_"));

    sched.start(ctx.clone());

    // 轮询出现 drain 任务
    let mut tid: Option<String> = None;
    for _ in 0..100 {
        let tasks = ctx.repo.lock().unwrap().list_tasks(10, 0).unwrap();
        if let Some(first) = tasks.as_array().and_then(|a| a.first()) {
            tid = first.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
            if tid.is_some() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    sched.stop();
    let tid = tid.expect("调度器应通过 TaskService.submit 创建 drain 任务");

    let task = ctx.repo.lock().unwrap().get_task(&tid).unwrap().unwrap();
    assert_eq!(task["type"], "drain");
    let params = &task["params"];
    assert_eq!(params["dry"], true, "定时 drain 必须恒 dry=true（红线）");
    assert_eq!(params["profile"], key);
    assert_eq!(params["limit"], 7);
    assert!(params["job_ids"].is_null());
}

// ---------------------------------------------------------------------------
// TaskService：register 幂等（先注册者生效）+ 失败任务落 failed
// ---------------------------------------------------------------------------
#[tokio::test]
async fn task_register_is_idempotent_first_wins() {
    let _g = fresh_env("reg");
    let repo = Repository::open().unwrap();
    let ctx = Arc::new(AppContext::new(repo));

    let exec_a: services::task::Executor = Arc::new(
        |_id: String, _p: Value, _l: services::task::LogFn, _c: Arc<AppContext>| -> services::task::BoxFuture {
            Box::pin(async { Ok(json!({"tag": "A"})) })
        },
    );
    let exec_b: services::task::Executor = Arc::new(
        |_id: String, _p: Value, _l: services::task::LogFn, _c: Arc<AppContext>| -> services::task::BoxFuture {
            Box::pin(async { Ok(json!({"tag": "B"})) })
        },
    );
    ctx.tasks.register("drain", exec_a);
    ctx.tasks.register("drain", exec_b); // 幂等：不应覆盖 A

    let tid = ctx
        .tasks
        .submit(ctx.clone(), "drain", "p", json!({}))
        .await
        .unwrap();
    let t = wait_terminal(&ctx, &tid).await;
    assert_eq!(t["status"], "succeeded", "task should succeed: {t:?}");
    assert_eq!(t["result"]["tag"], "A", "register 幂等：后注册不应覆盖先注册");
}

#[tokio::test]
async fn failing_executor_marks_task_failed() {
    let _g = fresh_env("failing");
    let repo = Repository::open().unwrap();
    let ctx = Arc::new(AppContext::new(repo));

    let exec: services::task::Executor = Arc::new(
        |_id: String, _p: Value, _l: services::task::LogFn, _c: Arc<AppContext>| -> services::task::BoxFuture {
            Box::pin(async { Err("boom-simulated".to_string()) })
        },
    );
    ctx.tasks.register("drain", exec);
    let tid = ctx
        .tasks
        .submit(ctx.clone(), "drain", "p", json!({}))
        .await
        .unwrap();
    let t = wait_terminal(&ctx, &tid).await;
    assert_eq!(t["status"], "failed");
    let err = t["error"].as_str().unwrap_or("");
    assert!(err.contains("boom-simulated"), "失败原因应写入 task.error: {err}");
}

#[tokio::test]
async fn task_cancel_queued_and_terminal_immutable() {
    let _g = fresh_env("cancel");
    let repo = Repository::open().unwrap();
    repo.create_task("queued1", "collect", "p", &json!({})).unwrap();
    let ctx = Arc::new(AppContext::new(repo));

    let c = services::task::cancel(&ctx, "queued1").unwrap().unwrap();
    assert_eq!(c["status"], "cancelled", "queued 任务可被取消");
    // 终态不可再变
    let c2 = services::task::cancel(&ctx, "queued1").unwrap().unwrap();
    assert_eq!(c2["status"], "cancelled");
    // 不存在返回 None
    assert!(services::task::cancel(&ctx, "missing").unwrap().is_none());
}

// ---------------------------------------------------------------------------
// browser：登录态分类（不读 Cookie）、find_browser env、confirm-login 时间戳
// ---------------------------------------------------------------------------
#[test]
fn browser_classify_login_states() {
    use services::browser::classify_login;
    assert_eq!(classify_login(&[]), (LoginState::NoBossPage, false));
    assert_eq!(
        classify_login(&[json!({"type": "page", "url": "https://example.com"})]),
        (LoginState::NoBossPage, false)
    );
    assert_eq!(
        classify_login(&[json!({
            "type": "page",
            "url": "https://www.zhipin.com/web/user/?ka=header-login",
            "title": "登录"
        })]),
        (LoginState::NotLoggedIn, true)
    );
    assert_eq!(
        classify_login(&[json!({
            "type": "page",
            "url": "https://www.zhipin.com/web/geek/jobs?query=x",
            "title": "职位"
        })]),
        (LoginState::LoggedIn, true)
    );
    assert_eq!(
        classify_login(&[json!({
            "type": "page",
            "url": "https://www.zhipin.com/",
            "title": "BOSS直聘"
        })]),
        (LoginState::Unknown, true)
    );
}

#[test]
fn browser_find_browser_env_override() {
    let _g = lock();
    let dir = std::env::temp_dir().join(format!("boss_findbrowser_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("chrome.exe");
    std::fs::write(&fake, b"").unwrap();

    let prev = std::env::var("BOSS_BROWSER").ok();
    std::env::set_var("BOSS_BROWSER", &fake);
    assert_eq!(services::browser::find_browser(), Some(fake.clone()));
    match prev {
        Some(v) => std::env::set_var("BOSS_BROWSER", v),
        None => std::env::remove_var("BOSS_BROWSER"),
    }
}

#[tokio::test]
async fn browser_confirm_login_persists_timestamp_only() {
    let _g = fresh_env("confirm");
    let repo = Repository::open().unwrap();
    let ctx = Arc::new(AppContext::new(repo));
    let out = services::browser::confirm_login(&ctx).unwrap();
    assert_eq!(out["ok"], true);
    let ts = out["confirmed_at"].as_str().unwrap_or("");
    assert!(!ts.is_empty());
    let stored = ctx
        .repo
        .lock()
        .unwrap()
        .get_setting("boss_login_confirmed_at", "");
    assert_eq!(stored, ts, "confirm-login 仅持久化确认时间戳");
}

#[test]
fn resume_render_html_reads_profile_from_sqlite() {
    let _g = fresh_env("resume_db");
    let repo = Repository::open().unwrap();
    repo.upsert_profile(
        "p_resume",
        "简历测试",
        &json!({
            "key": "p_resume", "label": "简历测试", "direction": "后端实习",
            "name": "张三", "headline": "测试标题", "queries": ["测试"], "cities": ["深圳"]
        }),
    )
    .unwrap();
    let ctx = Arc::new(AppContext::new(repo));
    // 没有磁盘 profiles/p_resume.json 也应能渲染（SQLite 单一数据源）
    let html = services::resume::render_html(&ctx, "p_resume").expect("应能从数据库读取岗位族");
    assert!(html.contains("张三"));
    assert!(services::resume::render_html(&ctx, "missing").is_err());
}
