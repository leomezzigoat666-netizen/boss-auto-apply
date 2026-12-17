//! 任务状态机服务：建 task、执行、日志落文件、流转 status。
//! 逐字对齐 task_service.py：queued→running→succeeded/failed/cancelled；
//! register 幂等（防 CR-002 执行器覆盖）；全部参数经 params 传递。
use crate::AppContext;
use contract::models::allowed_transition;
use data::Repository;
use serde_json::{json, Value as Json};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture = Pin<Box<dyn Future<Output = Result<Json, String>> + Send>>;
pub type LogFn = Arc<dyn Fn(&str, &str) + Send + Sync>;
pub type Executor = Arc<dyn Fn(String, Json, LogFn, Arc<AppContext>) -> BoxFuture + Send + Sync>;

/// 任务服务：执行器注册表 + 提交入口。
pub struct TaskService {
    executors: Mutex<HashMap<String, Executor>>,
}

impl TaskService {
    pub fn new() -> Self { Self { executors: Mutex::new(HashMap::new()) } }

    /// 幂等注册：同 kind 只保留首次注册的执行器（杜绝 CR-002 串扰）。
    pub fn register(&self, kind: &str, exec: Executor) {
        let mut map = self.executors.lock().unwrap();
        map.entry(kind.to_string()).or_insert(exec);
    }

    pub fn has(&self, kind: &str) -> bool {
        self.executors.lock().unwrap().contains_key(kind)
    }

    /// submit：建 task(queued) + spawn tokio 任务 + 返回 task_id。
    /// 所有参数经 params 传入，执行器只从 params 取值。
    pub async fn submit(
        &self, ctx: Arc<AppContext>, kind: &str, profile_key: &str, params: Json,
    ) -> Result<String, String> {
        let id = format!("{}", uuid::Uuid::new_v4().simple());
        let id = &id[..12.min(id.len())];
        let log_path = log_path(id);
        {
            let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
            repo.create_task(id, kind, profile_key, &params).map_err(|e| e.to_string())?;
            let total = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(0);
            let _ = repo.update_task(id, &[
                ("log_path".into(), json!(log_path.to_string_lossy().to_string())),
                ("total".into(), json!(total)),
            ]);
        }
        let exec = {
            let map = self.executors.lock().unwrap();
            map.get(kind).cloned().ok_or_else(|| format!("no executor for type={}", kind))?
        };
        let tid = id.to_string();
        let kind_owned = kind.to_string();
        let params2 = params.clone();
        let ctx2 = ctx.clone();
        let log_fn: LogFn = Arc::new(move |level: &str, msg: &str| {
            write_log(&log_path, level, msg);
        });
        let svc_log = log_fn.clone();
        tokio::spawn(async move {
            execute(tid, kind_owned, params2, ctx2, exec, svc_log).await;
        });
        Ok(id.to_string())
    }
}

fn log_path(task_id: &str) -> PathBuf {
    data::db::task_logs_dir().join(format!("{}.log", task_id))
}

fn write_log(path: &std::path::Path, level: &str, msg: &str) {
    use std::io::Write;
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} [{}] {}", ts, level, msg);
    }
}

/// 状态流转：经 allowed_transition 校验，非法流转拒绝。
fn transition(repo: &Repository, task_id: &str, to: contract::models::TaskStatus, extra: &[ (String, Json) ]) -> Result<(), String> {
    let cur = repo.get_task(task_id).map_err(|e| e.to_string())?
        .ok_or_else(|| format!("task not found: {}", task_id))?;
    let status_str = cur.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let from = match status_str {
        "queued" => contract::models::TaskStatus::Queued,
        "running" => contract::models::TaskStatus::Running,
        "succeeded" => contract::models::TaskStatus::Succeeded,
        "failed" => contract::models::TaskStatus::Failed,
        "cancelled" => contract::models::TaskStatus::Cancelled,
        _ => return Err(format!("unknown status: {}", status_str)),
    };
    if !allowed_transition(from, to) {
        return Err(format!("illegal transition {} -> {}", status_str, to.as_str()));
    }
    let mut fields: Vec<(String, Json)> = extra.to_vec();
    fields.push(("status".into(), json!(to.as_str())));
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    if to == contract::models::TaskStatus::Running {
        fields.push(("started".into(), json!(ts)));
    }
    if matches!(to, contract::models::TaskStatus::Succeeded | contract::models::TaskStatus::Failed | contract::models::TaskStatus::Cancelled) {
        fields.push(("finished".into(), json!(ts)));
    }
    repo.update_task(task_id, &fields).map_err(|e| e.to_string())
}

async fn execute(
    task_id: String, kind: String, params: Json, ctx: Arc<AppContext>, exec: Executor, log: LogFn,
) {
    let run = async {
        {
            let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
            transition(&repo, &task_id, contract::models::TaskStatus::Running, &[])?;
        }
        let result = exec(task_id.clone(), params, log.clone(), ctx.clone()).await?;
        {
            let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
            transition(&repo, &task_id, contract::models::TaskStatus::Succeeded,
                &[("progress".into(), json!(100)), ("result".into(), result)])?;
        }
        log("INFO", &format!("task {} succeeded", task_id));
        Ok::<(), String>(())
    };
    if let Err(e) = run.await {
        if let Ok(repo) = ctx.repo.lock() {
            let _ = transition(&repo, &task_id, contract::models::TaskStatus::Failed,
                &[("error".into(), json!(format!("{}:{}", kind, e)))]);
        }
        log("ERROR", &format!("task {} failed: {}", task_id, e));
    }
}

/// cancel：queued/running → cancelled（终态不变）。
pub fn cancel(ctx: &AppContext, task_id: &str) -> Result<Option<Json>, String> {
    let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
    let cur = repo.get_task(task_id).map_err(|e| e.to_string())?;
    let Some(c) = cur else { return Ok(None); };
    let status = c.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status == "queued" || status == "running" {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        repo.update_task(task_id, &[
            ("status".into(), json!("cancelled")),
            ("finished".into(), json!(ts)),
        ]).map_err(|e| e.to_string())?;
    }
    repo.get_task(task_id).map_err(|e| e.to_string())
}

pub fn get(ctx: &AppContext, task_id: &str) -> Result<Option<Json>, String> {
    ctx.repo.lock().map_err(|e| e.to_string())?.get_task(task_id).map_err(|e| e.to_string())
}

pub fn list(ctx: &AppContext, limit: i64, offset: i64) -> Result<Json, String> {
    ctx.repo.lock().map_err(|e| e.to_string())?.list_tasks(limit, offset).map_err(|e| e.to_string())
}

pub fn read_log(ctx: &AppContext, task_id: &str, limit: usize) -> Vec<String> {
    let path = {
        let repo = match ctx.repo.lock() { Ok(r) => r, Err(_) => return vec![] };
        match repo.get_task(task_id) {
            Ok(Some(t)) => {
                let p = t.get("log_path").and_then(|v| v.as_str()).unwrap_or("");
                if p.is_empty() { log_path(task_id) } else { PathBuf::from(p) }
            }
            _ => return vec![],
        }
    };
    match std::fs::read_to_string(path) {
        Ok(s) => s.lines().rev().take(limit).map(str::to_string).collect::<Vec<_>>().into_iter().rev().collect(),
        Err(_) => vec![],
    }
}
