//! 定时任务路由：列表/新建/更新启停/删除。
//! PUT/DELETE 路径为 /scheduler/{jid}（与前端 client.ts 逐字一致；前端零改动硬约束）。
use axum::extract::{Path, State};
use axum::Json;
use serde_json::Value;

use crate::error::ApiResult;
use crate::state::AppState;

/// GET /api/scheduler
pub async fn list(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(state.scheduler.list(&state.ctx)))
}

/// POST /api/scheduler
pub async fn create(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    Ok(Json(state.scheduler.create(&state.ctx, &body)?))
}

/// PUT /api/scheduler/{jid}
pub async fn update(State(state): State<AppState>, Path(jid): Path<String>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    Ok(Json(state.scheduler.update(&state.ctx, &jid, &body)?))
}

/// DELETE /api/scheduler/{jid}
pub async fn delete(State(state): State<AppState>, Path(jid): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(state.scheduler.delete(&state.ctx, &jid)?))
}
