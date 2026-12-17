//! 投递路由：POST /api/apply（默认 dry，真实投递须 confirm=true）。
use axum::Json;
use axum::extract::State;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::state::AppState;
use contract::error::{confirm_required, not_found, ApiError};

/// 危险操作校验：dry=false 必须 confirm=true（红线）。
fn verify_confirm(dry: bool, confirm: bool) -> Result<(), ApiError> {
    if !dry && !confirm { Err(confirm_required()) } else { Ok(()) }
}

/// POST /api/apply
pub async fn apply(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let dry = body.get("dry").and_then(|v| v.as_bool()).unwrap_or(true);
    let confirm = body.get("confirm").and_then(|v| v.as_bool()).unwrap_or(false);
    verify_confirm(dry, confirm)?;
    let key = body.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let exists = state.ctx.repo.lock().unwrap().get_profile(&key)
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, format!("{}", e)))?.is_some();
    if !exists { return Err(not_found("profile")); }
    // dry / profile / job_ids 全部经 params 传递（CR-002）。
    let id = state.ctx.tasks.submit(state.ctx.clone(), "drain", &key, body).await
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, e))?;
    Ok(Json(json!({"task_id": id})))
}
