//! 一次性迁移：reports/*.json 与 profiles/*.json 导入 SQLite（幂等，可重复执行）。
//! 对齐 server/data/migrate.py；靠去重键与唯一约束保证不重复。
use crate::{db, repository::Repository};
use serde_json::{json, Value as Json};
use std::collections::HashSet;
use std::path::Path;

fn load_json(path: &Path) -> Option<Json> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn migrate_profiles(repo: &Repository) -> usize {
    let mut n = 0;
    let dir = db::profiles_dir();
    let Ok(entries) = std::fs::read_dir(dir) else { return 0; };
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("json") { continue; }
        let Some(data) = load_json(&path) else { continue; };
        if !data.is_object() { continue; }
        let obj = data.as_object().unwrap();
        let key = obj.get("key").and_then(|v| v.as_str()).map(str::to_string)
            .unwrap_or_else(|| path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string());
        let label = obj.get("label").and_then(|v| v.as_str()).unwrap_or("");
        if repo.upsert_profile(&key, label, &data).is_ok() { n += 1; }
    }
    n
}

pub fn migrate_pools(repo: &Repository) -> usize {
    let mut n = 0;
    let dir = db::reports_dir();
    let Ok(entries) = std::fs::read_dir(dir) else { return 0; };
    for e in entries.flatten() {
        let path = e.path();
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !(name.starts_with("pool_") && name.ends_with(".json")) { continue; }
        let Some(data) = load_json(&path) else { continue; };
        let family = &name[5..name.len()-5];
        let Some(jobs) = data.get("jobs").and_then(|v| v.as_array()) else { continue; };
        for j in jobs {
            let g = |k: &str| j.get(k).and_then(|v| v.as_str()).unwrap_or("");
            let mut status = g("status");
            if !["pending","done","failed","dropped"].contains(&status) { status = "pending"; }
            if repo.upsert_job(family, g("company"), g("title"), g("area"), g("url"), g("city"),
                               status, g("result"), g("drop_reason")).is_ok() { n += 1; }
        }
    }
    n
}

pub fn migrate_records(repo: &Repository) -> usize {
    let path = db::reports_dir().join("已投记录.json");
    let Some(data) = load_json(&path) else { return 0; };
    let Some(items) = data.as_array() else { return 0; };
    let mut n = 0;
    for r in items {
        if !r.is_object() { continue; }
        let g = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let title = g("title");
        let card = { let c = g("card_title"); if c.is_empty() { title } else { c } };
        let ok = r.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        if repo.write_record_with_job_status(g("profile_key"), title, card, g("company"), g("url"),
                                               ok, g("result"), None).is_ok() { n += 1; }
    }
    n
}

pub fn migrate_greetings(repo: &Repository) -> usize {
    let path = db::reports_dir().join("used_greetings.json");
    let Some(data) = load_json(&path) else { return 0; };
    let Some(items) = data.as_array() else { return 0; };
    let mut n = 0;
    for t in items {
        if let Some(text) = t.as_str() {
            if repo.add_greeting(text) { n += 1; }
        }
    }
    let _ = repo.trim_greetings(contract::constants::USED_GREETINGS_KEEP as i64);
    n
}

/// 全量迁移入口（幂等）。返回各项计数。
pub fn migrate_all(repo: &Repository) -> Json {
    json!({
        "profiles": migrate_profiles(repo),
        "pools": migrate_pools(repo),
        "records": migrate_records(repo),
        "greetings": migrate_greetings(repo),
    })
}

/// 为测试暴露：判断 done_keys 集合是否含某键（复用 contract 口径）。
pub fn is_done(done: &HashSet<(String,String)>, company: &str, title: &str) -> bool {
    done.contains(&contract::job_key(company, title))
}
