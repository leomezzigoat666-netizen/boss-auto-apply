//! 收集执行器：submit 的执行体调用 engine::collect 对接 repository，返回 {added}。
//! 一次性注册；全部参数经 params 传递（CR-001/CR-002）。
use crate::task::{BoxFuture, Executor, LogFn};
use crate::AppContext;
use engine::{collect as eng_collect, collect_outcome};
use serde_json::{json, Value as Json};
use std::collections::HashSet;
use std::sync::Arc;

/// 生成 collect 执行器（在 main 启动时注册一次）。
pub fn executor() -> Executor {
    Arc::new(|_task_id: String, params: Json, log: LogFn, ctx: Arc<AppContext>| -> BoxFuture {
        Box::pin(async move {
            log("INFO", "collect start");
            let key = params.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let profile = {
                let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
                repo.get_profile(&key).map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("profile not found: {}", key))?
            };
            let profile_data = profile.get("data").cloned().unwrap_or_else(|| json!({}));
            let cities: Vec<String> = match params.get("cities").and_then(|v| v.as_array()) {
                Some(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
                None => profile_data.get("cities").and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_else(|| vec!["深圳".into()]),
            };
            let queries: Vec<String> = match params.get("queries").and_then(|v| v.as_array()) {
                Some(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
                None => profile_data.get("queries").and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default(),
            };
            let pages = params.get("pages").and_then(|v| v.as_i64()).unwrap_or(1);
            let done: HashSet<(String,String)> = {
                let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
                repo.get_done_keys(Some(&key)).map_err(|e| e.to_string())?
            };
            let upsert_ctx = ctx.clone();
            let upsert = move |pk: &str, company: &str, title: &str, area: &str, url: &str, city: &str, status: &str| -> i64 {
                match upsert_ctx.repo.lock() {
                    Ok(repo) => repo.upsert_job(pk, company, title, area, url, city, status, "", "").unwrap_or(0),
                    Err(_) => 0,
                }
            };
            // 懒连接常驻 CDP（进程内复用，不 subprocess node）。
            {
                let mut guard = ctx.cdp.lock().await;
                if guard.is_none() {
                    *guard = Some(engine::CdpClient::connect(contract::constants::CDP_PORT).await
                        .map_err(|e| format!("{}", e))?);
                }
            }
            let added = {
                let mut client_guard = ctx.cdp.lock().await;
                let client = client_guard.as_mut().ok_or_else(|| "cdp not ready".to_string())?;
                eng_collect(client, &key, &profile_data, &cities, &queries, pages, done, &upsert).await
                    .map_err(|e| format!("{}", e))?
            };
            log("INFO", &format!("collect done added={}", added));
            Ok(collect_outcome(added))
        })
    })
}
