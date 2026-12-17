//! 日志路由：按 task_id 读取任务日志文件条目。
use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct LogQuery {
    #[serde(default)]
    pub task_id: String,
    #[serde(default)]
    pub level: String,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
fn default_limit() -> usize { 200 }

/// GET /api/logs
pub async fn logs(State(state): State<AppState>, Query(q): Query<LogQuery>) -> ApiResult<Json<Value>> {
    if q.task_id.is_empty() { return Ok(Json(json!([]))); }
    let mut lines = services::task::read_log(&state.ctx, &q.task_id, q.limit);
    if !q.level.is_empty() {
        let tag = format!("[{}]", q.level.to_uppercase());
        lines.retain(|l| l.contains(&tag));
    }
    let out: Vec<Value> = lines.into_iter().map(|l| json!({"line": l})).collect();
    Ok(Json(Value::Array(out)))
}
