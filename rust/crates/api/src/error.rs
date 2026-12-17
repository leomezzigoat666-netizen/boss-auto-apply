//! 统一错误映射：contract::ApiError 已实现 IntoResponse（状态码 + {"detail","code"}）。
//! 本模块仅重导出便捷类型，单一权威在 contract。
pub use contract::error::{status_for, ApiError};

/// 便捷 Result 别名。
pub type ApiResult<T> = Result<T, ApiError>;
