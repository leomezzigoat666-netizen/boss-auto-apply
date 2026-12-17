//! 调研路由：触发调研（返回 task_id）/ 结果列表 / 详情。
use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::state::AppState;
use contract::error::not_found;

#[derive(Debug, Deserialize)]
pub struct ListQuery { #[serde(default)] pub profile: String }

/// POST /api/survey
pub async fn run(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let key = body.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let id = state.ctx.tasks.submit(state.ctx.clone(), "survey", &key, body).await
        .map_err(|e| contract::error::engine_failed(e))?;
    Ok(Json(json!({"task_id": id})))
}

/// GET /api/survey
pub async fn list(State(state): State<AppState>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let p = if q.profile.is_empty() { None } else { Some(q.profile.as_str()) };
    Ok(Json(services::survey::list(&state.ctx, p)?))
}

/// GET /api/survey/{id}
pub async fn get(State(state): State<AppState>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    services::survey::get(&state.ctx, id)?.map(Json).ok_or_else(|| not_found("research"))
}
