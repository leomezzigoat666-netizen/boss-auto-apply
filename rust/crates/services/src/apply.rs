//! 投递执行器：submit 的执行体调用 engine::drain → engine::apply_one，
//! 结果经 data::write_record_with_job_status 单事务落库，返回 {sent,failed,aborted,items}。
//! 红线：dry 默认 true、成功仅 startswith("sent")、连续 4 次中止、投递间隔 0.8s、dry 不写库。
use crate::task::{BoxFuture, Executor, LogFn};
use crate::AppContext;
use engine::{apply_one, drain_plan, is_sent, Job};
use serde_json::{json, Value as Json};
use std::sync::Arc;

pub fn executor() -> Executor {
    Arc::new(|_task_id: String, params: Json, log: LogFn, ctx: Arc<AppContext>| -> BoxFuture {
        Box::pin(async move {
            log("INFO", "drain start");
            let key = params.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let limit = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(12).max(0) as usize;
            let dry = params.get("dry").and_then(|v| v.as_bool()).unwrap_or(true);
            let job_ids: Option<Vec<i64>> = params.get("job_ids").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_i64()).collect());

            let (profile_data, pending): (Json, Vec<Json>) = {
                let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
                let profile = repo.get_profile(&key).map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("profile not found: {}", key))?;
                let data = profile.get("data").cloned().unwrap_or_else(|| json!({}));
                let done = repo.get_done_keys(Some(&key)).map_err(|e| e.to_string())?;
                let mut all = repo.list_jobs(Some(&key), Some("pending"), 100, 0)
                    .map_err(|e| e.to_string())?;
                if let Some(ids) = &job_ids {
                    all = all.as_array().cloned().unwrap_or_default().into_iter()
                        .filter(|j| j.get("id").and_then(|v| v.as_i64()).map(|id| ids.contains(&id)).unwrap_or(false))
                        .collect::<Vec<_>>().into();
                }
                let arr = all.as_array().cloned().unwrap_or_default();
                let todo = drain_plan(&arr, limit, &done);
                (data, todo)
            };

            // 懒连接常驻 CDP。
            {
                let mut guard = ctx.cdp.lock().await;
                if guard.is_none() {
                    *guard = Some(engine::CdpClient::connect(contract::constants::CDP_PORT).await
                        .map_err(|e| format!("{}", e))?);
                }
            }
            let mut used: Vec<String> = {
                let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
                repo.load_greetings()
            };

            let mut sent = 0usize;
            // 与基线 adapter.py:276-298 一致：failed 是「连续失败计数」，成功时清零；
            // dry-run 不计成功也不计失败（CR-002）。
            let mut failed = 0usize;
            let mut aborted = false;
            let mut items: Vec<Json> = Vec::new();

            for j in &pending {
                if sent >= limit { break; }
                let job = Job::from_json(j);
                let job_id = j.get("id").and_then(|v| v.as_i64());
                let title = j.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let company = j.get("company").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let res = {
                    let mut guard = ctx.cdp.lock().await;
                    let client = guard.as_mut().ok_or_else(|| "cdp not ready".to_string())?;
                    apply_one(client, job, &profile_data, dry, &used).await
                        .map_err(|e| format!("{}", e))
                };
                let res = res.unwrap_or_else(|e| format!("error:EngineFailed:{}", e));
                let ok = is_sent(&res);

                // CR-003：话术历史去重落库（对齐基线 pipeline.make_greeting 内部 _save_used）：
                // 每轮从结果串提取话术写 used_greetings + 同步进内存 used（dry 也写，dry 红线仅限 records/jobs.status）。
                if let Some(greeting_text) = extract_greeting(&res) {
                    if let Ok(repo) = ctx.repo.lock() {
                        repo.add_greeting(&greeting_text);
                    }
                    if !used.iter().any(|x| x == &greeting_text) {
                        used.push(greeting_text);
                    }
                }

                // items 形状与基线 adapter.py:287-288 对齐（CR-009）。
                items.push(json!({
                    "id": job_id, "title": title, "company": company,
                    "ok": ok, "result": res, "dry": dry
                }));
                log("INFO", &format!("{} | {}", title, res));

                // 非 dry 才写 records + 改 jobs.status（单事务）；dry 不写库。
                if !dry {
                    let repo = ctx.repo.lock().map_err(|e| e.to_string())?;
                    repo.write_record_with_job_status(
                        &key, &title, &title, &company,
                        j.get("url").and_then(|v| v.as_str()).unwrap_or(""),
                        ok, &res, job_id,
                    ).map_err(|e| e.to_string())?;
                }

                // CR-002：dry-run 不计成功也不计失败（对齐 adapter.py:289-290 `if dry: continue`）。
                if dry {
                    engine::throttle_apply().await;
                    continue;
                }

                if ok { sent += 1; failed = 0; }
                else {
                    failed += 1;
                    if failed >= contract::constants::MAX_CONSECUTIVE_FAILS {
                        log("ERROR", "连续 4 次失败，中止投递");
                        aborted = true;
                        break;
                    }
                }
                engine::throttle_apply().await;
            }

            // 批次末裁剪 used_greetings 保留最近 USED_GREETINGS_KEEP(500) 条（对齐 pipeline.py:81）。
            if let Ok(repo) = ctx.repo.lock() {
                let _ = repo.trim_greetings(contract::constants::USED_GREETINGS_KEEP as i64);
            }

            Ok(json!({"sent": sent, "failed": failed, "aborted": aborted, "items": items}))
        })
    })
}

/// 从 apply_one 结果串提取话术（dry:<话术> 或 <res>|<话术>）；无话术返回 None。
/// 对齐基线：make_greeting 生成话术时即写历史（即使后续 open_chat 失败/dry）。
fn extract_greeting(res: &str) -> Option<String> {
    if let Some(g) = res.strip_prefix("dry:") {
        if !g.is_empty() { return Some(g.to_string()); }
    }
    if let Some((_, g)) = res.split_once('|') {
        if !g.is_empty() { return Some(g.to_string()); }
    }
    None
}
