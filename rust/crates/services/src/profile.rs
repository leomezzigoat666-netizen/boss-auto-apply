//! 岗位族服务：校验 key/queries/城市码，CRUD 经 repo 落库，activate 唯一 current。
//! SQLite 为岗位族唯一数据源；界面与简历/同步统一读写数据库，不再依赖磁盘 JSON。
use crate::AppContext;
use contract::error::{not_found, validation, ApiError};
use engine::filter::code_for_city;
use serde_json::{json, Value as Json};

fn validate(data: &Json) -> Result<(), ApiError> {
    let obj = data.as_object().ok_or_else(|| validation("profile 必须是对象"))?;
    let key = obj.get("key").and_then(|v| v.as_str()).unwrap_or("").trim();
    if key.is_empty() { return Err(validation("缺少 key")); }
    let queries = obj.get("queries").and_then(|v| v.as_array());
    if queries.map(|a| a.is_empty()).unwrap_or(true) { return Err(validation("缺少 queries")); }
    let cities: Vec<String> = match obj.get("cities").and_then(|v| v.as_array()) {
        Some(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        None => vec!["深圳".into()],
    };
    for c in &cities {
        if code_for_city(c).is_none() { return Err(validation(format!("未知城市: {}", c))); }
    }
    Ok(())
}

pub fn list(ctx: &AppContext) -> Result<Json, ApiError> {
    ctx.repo.lock().unwrap().list_profiles().map_err(|e| validation(format!("list profiles: {}", e)))
}

pub fn get(ctx: &AppContext, key: &str) -> Result<Json, ApiError> {
    ctx.repo.lock().unwrap().get_profile(key)
        .map_err(|e| validation(format!("get profile: {}", e)))?
        .ok_or_else(|| not_found("profile"))
}

/// 新建/更新（upsert）。key 以路径为准。
pub fn upsert(ctx: &AppContext, key: &str, body: &Json) -> Result<Json, ApiError> {
    let mut data = body.clone();
    if let Some(obj) = data.as_object_mut() { obj.insert("key".into(), json!(key)); }
    validate(&data)?;
    let label = body.get("label").and_then(|v| v.as_str()).unwrap_or("");
    ctx.repo.lock().unwrap().upsert_profile(key, label, &data)
        .map_err(|e| validation(format!("upsert profile: {}", e)))
}

pub fn delete(ctx: &AppContext, key: &str) -> Result<Json, ApiError> {
    let deleted = ctx.repo.lock().unwrap().delete_profile(key)
        .map_err(|e| validation(format!("delete profile: {}", e)))?;
    Ok(json!({"deleted": deleted}))
}

pub fn activate(ctx: &AppContext, key: &str) -> Result<Json, ApiError> {
    let ok = ctx.repo.lock().unwrap().activate_profile(key)
        .map_err(|e| validation(format!("activate: {}", e)))?;
    if !ok { return Err(not_found("profile")); }
    get(ctx, key)
}
