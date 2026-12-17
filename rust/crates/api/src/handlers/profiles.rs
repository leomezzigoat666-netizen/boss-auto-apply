//! Profile 路由：列表/新建/详情/更新/删除/切换 current。
use axum::extract::{Path, State};
use axum::Json;
use serde_json::Value;

use crate::error::ApiResult;
use crate::state::AppState;

/// GET /api/profiles
pub async fn list(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(services::profile::list(&state.ctx)?))
}

/// POST /api/profiles
pub async fn create(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let key = body.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
    Ok(Json(services::profile::upsert(&state.ctx, &key, &body)?))
}

/// GET /api/profiles/{key}
pub async fn get(State(state): State<AppState>, Path(key): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(services::profile::get(&state.ctx, &key)?))
}

/// PUT /api/profiles/{key}
pub async fn update(
    State(state): State<AppState>, Path(key): Path<String>, Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    Ok(Json(services::profile::upsert(&state.ctx, &key, &body)?))
}

/// DELETE /api/profiles/{key}
pub async fn delete(State(state): State<AppState>, Path(key): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(services::profile::delete(&state.ctx, &key)?))
}

/// POST /api/profiles/{key}/activate
pub async fn activate(State(state): State<AppState>, Path(key): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(services::profile::activate(&state.ctx, &key)?))
}
