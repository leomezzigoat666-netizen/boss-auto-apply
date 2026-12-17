//! 浏览器登录授权路由：status/launch/confirm-login（不读 Cookie）。
use axum::extract::State;
use axum::Json;
use serde_json::Value;

use crate::error::ApiResult;
use crate::state::AppState;

/// GET /api/browser/status
pub async fn status(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(services::browser::status(&state.ctx).await?)?))
}

/// POST /api/browser/launch
pub async fn launch(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(services::browser::launch(&state.ctx).await?))
}

/// POST /api/browser/confirm-login
pub async fn confirm_login(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(services::browser::confirm_login(&state.ctx)?))
}
