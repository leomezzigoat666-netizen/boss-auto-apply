//! 收集编排：多城市×多关键词搜索 + keep 过滤 + job_key 去重 + 边搜边 upsert。
//! 经注入的 upsert 回调写库（engine 不直接依赖 data crate）；搜索间隔 THROTTLE_SEARCH=0.5s。
use crate::{boss, cdp::CdpClient, filter};
use contract::constants::THROTTLE_SEARCH;
use contract::error::ApiError;
use serde_json::{json, Value as Json};
use std::collections::HashSet;
use std::time::Duration;

/// upsert 回调签名：(profile_key, company, title, area, url, city, status) -> job id。
pub type UpsertFn = dyn Fn(&str, &str, &str, &str, &str, &str, &str) -> i64 + Send + Sync;

/// collect：返回新增数。cities/queries/pages 由参数给定（对齐 collect_service.enqueue）。
pub async fn collect(
    client: &mut CdpClient,
    profile_key: &str,
    profile: &Json,
    cities: &[String],
    queries: &[String],
    pages: i64,
    done: HashSet<(String, String)>,
    upsert: &UpsertFn,
) -> Result<usize, ApiError> {
    let mut known = done;
    let mut added = 0usize;
    for city in cities {
        let Some(code) = filter::code_for_city(city) else {
            // 未知城市跳过（collect.py:74）
            continue;
        };
        for kw in queries {
            for page in 1..=pages.max(1) {
                let cards = boss::search(client, kw, code, page).await?;
                if cards.is_empty() { break; }
                tokio::time::sleep(Duration::from_secs_f64(THROTTLE_SEARCH)).await;
                for j in cards {
                    let jj = j.to_json();
                    let (ok, _why) = filter::keep(&jj, profile);
                    if !ok { continue; }
                    let key = contract::job_key(&j.company, &j.title);
                    if known.contains(&key) { continue; }
                    known.insert(key);
                    upsert(profile_key, &j.company, &j.title, &j.area, &j.url, city, "pending");
                    added += 1;
                }
            }
        }
    }
    Ok(added)
}

/// 收集结果 JSON 包装（{added}）。
pub fn outcome(added: usize) -> Json { json!({"added": added}) }
