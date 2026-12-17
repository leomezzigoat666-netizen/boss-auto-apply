//! contract：所有 crate 的公共契约（冻结）。错误体 / 常量 / 去重键 / 领域模型 / 状态机。
pub mod constants;
pub mod error;
pub mod keys;
pub mod models;

pub use error::{
    bad_request, browser_failed, confirm_required, engine_failed, not_found, not_implemented,
    validation, ApiError, ErrorCode,
};
pub use keys::{job_key, title_norm};
pub use models::{
    allowed_transition, ApplyRequest, BrowserStatus, Job, JobStats, LoginState, TaskCreated,
    TaskStatus,
};
