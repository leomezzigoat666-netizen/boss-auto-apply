//! 统一错误码与错误体契约（冻结）。
//! 与 0.2.0.0 `server/api/deps.py::_Codes` 七码逐项一致；序列化严格为 `{"detail","code"}`。
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use std::fmt;
use utoipa::ToSchema;

/// 错误码枚举（恰好七种，冻结，不得新增私有码）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub enum ErrorCode {
    #[serde(rename = "ERR_BAD_REQUEST")]
    BadRequest,
    #[serde(rename = "ERR_CONFIRM_REQUIRED")]
    ConfirmRequired,
    #[serde(rename = "ERR_NOT_FOUND")]
    NotFound,
    #[serde(rename = "ERR_ENGINE_FAILED")]
    EngineFailed,
    #[serde(rename = "ERR_NOT_IMPLEMENTED")]
    NotImplemented,
    #[serde(rename = "ERR_VALIDATION")]
    Validation,
    #[serde(rename = "ERR_BROWSER_FAILED")]
    BrowserFailed,
}

impl ErrorCode {
    /// 供文档/测试用的字符串形式。
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorCode::BadRequest => "ERR_BAD_REQUEST",
            ErrorCode::ConfirmRequired => "ERR_CONFIRM_REQUIRED",
            ErrorCode::NotFound => "ERR_NOT_FOUND",
            ErrorCode::EngineFailed => "ERR_ENGINE_FAILED",
            ErrorCode::NotImplemented => "ERR_NOT_IMPLEMENTED",
            ErrorCode::Validation => "ERR_VALIDATION",
            ErrorCode::BrowserFailed => "ERR_BROWSER_FAILED",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 统一 API 错误体：序列化结果严格为 `{"detail": "...", "code": "ERR_XXX"}`。
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApiError {
    pub detail: String,
    pub code: ErrorCode,
}

impl ApiError {
    pub fn new(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self { detail: detail.into(), code }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for ApiError {}

/// 便捷构造器（与 Python deps.fail / not_found / verify_confirm 语义一致）。
pub fn bad_request(detail: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::BadRequest, detail)
}
pub fn confirm_required() -> ApiError {
    ApiError::new(
        ErrorCode::ConfirmRequired,
        "危险操作需要 confirm=true（真实投递/在线简历同步）",
    )
}
pub fn not_found(what: &str) -> ApiError {
    ApiError::new(ErrorCode::NotFound, format!("{} not found", what))
}
pub fn validation(detail: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::Validation, detail)
}
pub fn engine_failed(detail: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::EngineFailed, detail)
}
pub fn not_implemented(detail: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::NotImplemented, detail)
}
pub fn browser_failed(detail: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::BrowserFailed, detail)
}

/// 错误码 → HTTP 状态码（对齐 0.2.0.0 deps.fail 调用点）。
pub fn status_for(code: ErrorCode) -> StatusCode {
    match code {
        ErrorCode::BadRequest | ErrorCode::ConfirmRequired | ErrorCode::Validation
        | ErrorCode::BrowserFailed => StatusCode::BAD_REQUEST,
        ErrorCode::NotFound => StatusCode::NOT_FOUND,
        ErrorCode::NotImplemented => StatusCode::NOT_IMPLEMENTED,
        ErrorCode::EngineFailed => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// axum 响应映射：状态码 + {"detail","code"} JSON（code 经 rename）。
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (status_for(self.code), Json(self)).into_response()
    }
}

/// 便于 handlers 用 `?` 传播 serde/string 错误。
impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        engine_failed(format!("serialize: {}", e))
    }
}
impl From<String> for ApiError {
    fn from(e: String) -> Self { engine_failed(e) }
}
impl From<&str> for ApiError {
    fn from(e: &str) -> Self { engine_failed(e.to_string()) }
}
