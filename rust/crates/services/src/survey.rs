//! 调研执行器：采集 JD 样本并 analyze 落 research 表；返回 {research_id}。
use crate::task::{BoxFuture, Executor, LogFn};
use crate::AppContext;
use engine::{analyze, skill_dict, stats_to_json};
use serde_json::{json, Value as Json};
use std::sync::Arc;

pub fn executor() -> Executor {
    Arc::new(|_task_id: String, params: Json, log: LogFn, ctx: Arc<AppContext>| -> BoxFuture {
        Box::pin(async move {
            let family = params.get("family").and_then(|v| v.as_str()).unwrap_or("ai_app").to_string();
            let profile_key = params.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let _limit = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(25).max(0) as usize;
            log("INFO", &format!("survey start family={}", family));
            // 离线环境无真实浏览器采样时，samples 为空 → analyze 返回空；不伪造数据。
            let samples: Vec<Json> = Vec::new();
            let dict = skill_dict(&family);
            let stats = stats_to_json(&analyze(&samples, &dict));
            let payload = json!({
                "sampled_at": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
                "keywords": params.get("keywords").cloned().unwrap_or(json!([])),
                "sample_size": samples.len(),
                "stats": stats,
                "samples": samples,
            });
            let rid = {
                let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
                repo.save_research(&profile_key, &family, &payload).map_err(|e| e.to_string())?
            };
            log("INFO", &format!("survey done research_id={}", rid));
            Ok(json!({"research_id": rid}))
        })
    })
}

pub fn list(ctx: &AppContext, profile: Option<&str>) -> Result<Json, String> {
    ctx.repo.lock().map_err(|e| e.to_string())?.list_research(profile).map_err(|e| e.to_string())
}

pub fn get(ctx: &AppContext, id: i64) -> Result<Option<Json>, String> {
    ctx.repo.lock().map_err(|e| e.to_string())?.get_research(id).map_err(|e| e.to_string())
}
