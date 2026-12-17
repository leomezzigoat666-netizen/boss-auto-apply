//! 进程内调度器：每 SCHEDULER_INTERVAL_SECS(5s) 扫描 settings.scheduler_jobs，到期只 submit。
//! CR-002：scheduler 只 submit（经 TaskService），不 register、不用闭包捕获参数覆盖执行器。
//! 定时 drain 恒 dry=true（红线）。
use crate::AppContext;
use contract::constants::SCHEDULER_INTERVAL_SECS;
use contract::error::{not_found, validation, ApiError};
use serde_json::{json, Value as Json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const SETTINGS_KEY: &str = "scheduler_jobs";

fn list_jobs(ctx: &AppContext) -> Vec<Json> {
    let raw = ctx.repo.lock().unwrap().get_setting(SETTINGS_KEY, "[]");
    serde_json::from_str(&raw).unwrap_or_else(|_| vec![])
}

fn save_jobs(ctx: &AppContext, jobs: &[Json]) -> Result<(), ApiError> {
    let raw = serde_json::to_string(jobs).map_err(|e| validation(format!("scheduler serialize: {}", e)))?;
    ctx.repo.lock().unwrap().set_setting(SETTINGS_KEY, &raw)
        .map_err(|e| validation(format!("scheduler save: {}", e)))
}

pub struct Scheduler {
    stop: Arc<AtomicBool>,
}

impl Scheduler {
    pub fn new() -> Self { Self { stop: Arc::new(AtomicBool::new(false)) } }

    pub fn list(&self, ctx: &AppContext) -> Json { Json::Array(list_jobs(ctx)) }

    pub fn create(&self, ctx: &AppContext, body: &Json) -> Result<Json, ApiError> {
        let kind = body.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if !["collect", "drain"].contains(&kind) { return Err(validation("invalid scheduler type")); }
        let mut jobs = list_jobs(ctx);
        let jid = format!("sch_{}", chrono::Utc::now().timestamp_millis());
        let job = json!({
            "id": jid,
            "profile": body.get("profile").and_then(|v| v.as_str()).unwrap_or(""),
            "type": kind,
            "interval": body.get("interval").and_then(|v| v.as_i64()).unwrap_or(300),
            "limit": body.get("limit").and_then(|v| v.as_i64()).unwrap_or(12),
            "enabled": body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
            "last_run": 0,
        });
        jobs.push(job.clone());
        save_jobs(ctx, &jobs)?;
        Ok(job)
    }

    pub fn update(&self, ctx: &AppContext, jid: &str, body: &Json) -> Result<Json, ApiError> {
        let mut jobs = list_jobs(ctx);
        let mut result: Option<Json> = None;
        if let Some(j) = jobs.iter_mut().find(|j| j.get("id").and_then(|v| v.as_str()) == Some(jid)) {
            for k in ["interval","limit","enabled","profile","type"] {
                if let Some(v) = body.get(k) {
                    if let Some(obj) = j.as_object_mut() { obj.insert(k.into(), v.clone()); }
                }
            }
            result = Some(j.clone());
        }
        match result {
            Some(r) => { save_jobs(ctx, &jobs)?; Ok(r) }
            None => Err(not_found("scheduler")),
        }
    }

    pub fn delete(&self, ctx: &AppContext, jid: &str) -> Result<Json, ApiError> {
        let jobs = list_jobs(ctx);
        let before = jobs.len();
        let kept: Vec<Json> = jobs.into_iter()
            .filter(|j| j.get("id").and_then(|v| v.as_str()) != Some(jid)).collect();
        let deleted = kept.len() < before;
        save_jobs(ctx, &kept)?;
        Ok(json!({"deleted": deleted}))
    }

    /// 启动后台扫描任务。
    pub fn start(&self, ctx: Arc<AppContext>) {
        let stop = self.stop.clone();
        tokio::spawn(async move {
            loop {
                if stop.load(Ordering::Relaxed) { break; }
                {
                    let mut due: Vec<Json> = Vec::new();
                    {
                        // 用 unwrap_or_else 恢复 poisoned guard，避免 guard 与 .await 共处同一表达式。
                        let repo = ctx.repo.lock().unwrap_or_else(|e| e.into_inner());
                        let raw = repo.get_setting(SETTINGS_KEY, "[]");
                        let mut jobs: Vec<Json> = serde_json::from_str(&raw).unwrap_or_else(|_| vec![]);
                        let now = chrono::Utc::now().timestamp();
                        let mut changed = false;
                        for j in jobs.iter_mut() {
                            if !j.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) { continue; }
                            let last = j.get("last_run").and_then(|v| v.as_i64()).unwrap_or(0);
                            let interval = j.get("interval").and_then(|v| v.as_i64()).unwrap_or(300);
                            if now - last < interval { continue; }
                            if let Some(obj) = j.as_object_mut() { obj.insert("last_run".into(), json!(now)); }
                            due.push(j.clone());
                            changed = true;
                        }
                        if changed {
                            let _ = repo.set_setting(SETTINGS_KEY, &serde_json::to_string(&jobs).unwrap_or_else(|_| "[]".into()));
                        }
                    }
                    for job in due {
                        let profile = job.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let has = {
                            let repo = match ctx.repo.lock() { Ok(r) => r, Err(_) => continue };
                            repo.get_profile(&profile).ok().flatten().is_some()
                        };
                        if !has { continue; }
                        let kind = job.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        let params = if kind == "drain" {
                            json!({"profile": profile, "limit": job.get("limit").and_then(|v| v.as_i64()).unwrap_or(12), "dry": true, "job_ids": null})
                        } else {
                            json!({"profile": profile, "pages": 1})
                        };
                        let _ = ctx.tasks.submit(ctx.clone(), kind, &profile, params).await;
                    }
                }
                tokio::time::sleep(Duration::from_secs(SCHEDULER_INTERVAL_SECS)).await;
            }
        });
    }

    pub fn stop(&self) { self.stop.store(true, Ordering::Relaxed); }
}
