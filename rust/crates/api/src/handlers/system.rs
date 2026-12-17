//! 系统路由：健康检查 + OpenAPI 文档。
use axum::extract::State;
use axum::Json;
use serde_json::json;

use crate::error::ApiResult;
use crate::state::AppState;

/// GET /api/health
pub async fn health(State(_state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    Ok(Json(json!({"status": "ok", "version": contract::constants::VERSION})))
}
