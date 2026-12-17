//! 简历路由：渲染/预览/下载/sync/projects.sync（后两者须 confirm=true）。
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::state::AppState;
use contract::error::{confirm_required, not_found, ApiError};

/// key 安全检查：拒绝路径分隔符、.. 与控制字符（防目录穿越）。
fn safe_key(key: &str) -> bool {
    !key.is_empty()
        && !key.contains('/')
        && !key.contains('\\')
        && !key.contains("..")
        && !key.chars().any(|c| c.is_control())
}

/// Content-Disposition：ASCII 兜底文件名 + RFC 5987 UTF-8 文件名；
/// PDF 为 attachment（按 resume_<key>.pdf 保存），HTML 预览为 inline。
fn content_disposition(is_html: bool, key: &str, ext: &str) -> String {
    let fallback: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let mut encoded = String::new();
    for b in key.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => encoded.push(*b as char),
            _ => encoded.push_str(&format!("%{:02X}", b)),
        }
    }
    let kind = if is_html { "inline" } else { "attachment" };
    format!(
        "{}; filename=\"resume_{}.{}\"; filename*=UTF-8''resume_{}.{}",
        kind, fallback, ext, encoded, ext
    )
}

fn verify(confirm: bool) -> Result<(), ApiError> { if !confirm { Err(confirm_required()) } else { Ok(()) } }

/// POST /api/resume/render
pub async fn render(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let key = body.get("profile").and_then(|v| v.as_str()).unwrap_or("");
    Ok(Json(services::resume::render_pdf(&state.ctx, key).await?))
}

#[derive(Debug, Deserialize)]
pub struct PreviewQuery { #[serde(default)] pub profile: String }

/// GET /api/resume/preview
pub async fn preview(Query(q): Query<PreviewQuery>) -> ApiResult<Json<Value>> {
    Ok(Json(services::resume::preview(&q.profile)))
}

#[derive(Debug, Deserialize)]
pub struct FileQuery { #[serde(default)] pub r#type: String }

/// GET /api/resume/file/{profile}
pub async fn file(
    State(state): State<AppState>,
    Path(profile): Path<String>,
    Query(q): Query<FileQuery>,
) -> ApiResult<Response> {
    if !safe_key(&profile) { return Err(not_found("resume file")); }
    let exists = state.ctx.repo.lock().unwrap().get_profile(&profile)
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, format!("{}", e)))?.is_some();
    if !exists { return Err(not_found("resume file")); }
    let is_html = q.r#type == "html";
    let ext = if is_html { "html" } else { "pdf" };
    let name = format!("resume_{}.{}", profile, ext);
    let path = data::db::reports_dir().join(std::path::Path::new(&name).file_name().unwrap_or_default());
    let bytes = std::fs::read(&path).map_err(|_| not_found("resume file"))?;
    let disposition = content_disposition(is_html, &profile, ext);
    let mut resp = (StatusCode::OK, bytes).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(if is_html { "text/html; charset=utf-8" } else { "application/pdf" }),
    );
    let value = HeaderValue::from_str(&disposition)
        .map_err(|_| ApiError::new(contract::error::ErrorCode::EngineFailed, "build content-disposition".to_string()))?;
    headers.insert(header::CONTENT_DISPOSITION, value);
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    Ok(resp)
}

/// POST /api/resume/sync
pub async fn sync(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let confirm = body.get("confirm").and_then(|v| v.as_bool()).unwrap_or(false);
    verify(confirm)?;
    let key = body.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let exists = state.ctx.repo.lock().unwrap().get_profile(&key)
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, format!("{}", e)))?.is_some();
    if !exists { return Err(not_found("profile")); }
    let id = state.ctx.tasks.submit(state.ctx.clone(), "resume_sync", &key, body).await
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, e))?;
    Ok(Json(json!({"task_id": id})))
}

/// POST /api/resume/projects/sync
pub async fn projects_sync(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let confirm = body.get("confirm").and_then(|v| v.as_bool()).unwrap_or(false);
    verify(confirm)?;
    let key = body.get("profile").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let exists = state.ctx.repo.lock().unwrap().get_profile(&key)
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, format!("{}", e)))?.is_some();
    if !exists { return Err(not_found("profile")); }
    let id = state.ctx.tasks.submit(state.ctx.clone(), "projects_sync", &key, body).await
        .map_err(|e| ApiError::new(contract::error::ErrorCode::EngineFailed, e))?;
    Ok(Json(json!({"task_id": id})))
}
