//! 岗位池路由：列表/统计/收集（长任务返回 task_id）。
use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::state::AppState;
use contract::error::{not_found, validation, ApiError};

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub status: String,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}
fn default_limit() -> i64 { 50 }

/// GET /api/jobs
pub async fn list(State(state): State<AppState>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let status = if q.status.is_empty() { None } else { Some(q.status.as_str()) };
    let profile = if q.profile.is_empty() { None } else { Some(q.profile.as_str()) };
    let rows = state.ctx.repo.lock().unwrap()
        .list_jobs(profile, status, q.limit, q.offset)
        .map_err(|_| validation("invalid job status"))?;
    Ok(Json(rows))
}

/// GET /api/jobs/stats
pub async fn stats(State(state): State<AppState>, Query(q): Query<StatsQuery>) -> ApiResult<Json<Value>> {
    let p = if q.profile.is_empty() { None } else { Some(q.profile.as_str()) };
    Ok(Json(state.ctx.repo.lock().unwrap().job_stats(p)
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, format!("{}", e)))?))
}

#[derive(Debug, Deserialize)]
pub struct StatsQuery { #[serde(default)] pub profile: String }

/// POST /api/jobs/collect
pub async fn collect(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let key = body.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let exists = state.ctx.repo.lock().unwrap().get_profile(&key)
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, format!("{}", e)))?.is_some();
    if !exists { return Err(not_found("profile")); }
    let id = state.ctx.tasks.submit(state.ctx.clone(), "collect", &key, body).await
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, e))?;
    Ok(Json(json!({"task_id": id})))
}
