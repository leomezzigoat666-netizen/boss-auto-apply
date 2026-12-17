//! 任务路由：列表/详情/取消/stream（SSE 首期 501）。
use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::Value;

use crate::error::ApiResult;
use crate::state::AppState;
use contract::error::{not_found, not_implemented};

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}
fn default_limit() -> i64 { 50 }

/// GET /api/tasks
pub async fn list(State(state): State<AppState>, Query(q): Query<ListQuery>) -> ApiResult<Json<Value>> {
    Ok(Json(services::task::list(&state.ctx, q.limit, q.offset)?))
}

/// GET /api/tasks/{id}
pub async fn get(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    services::task::get(&state.ctx, &id)?.map(Json).ok_or_else(|| not_found("task"))
}

/// POST /api/tasks/{id}/cancel
pub async fn cancel(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    services::task::cancel(&state.ctx, &id)?.map(Json).ok_or_else(|| not_found("task"))
}

/// GET /api/tasks/{id}/stream → 501 ERR_NOT_IMPLEMENTED
pub async fn stream(Path(_id): Path<String>) -> ApiResult<Json<Value>> {
    Err(not_implemented("SSE 流式首期未实现，请轮询 GET /api/tasks/{id}"))
}
