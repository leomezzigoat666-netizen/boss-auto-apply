//! 领域模型与 DTO（冻结，tech-design §3.3.6 / server/api/schemas.py）。
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// 任务状态机：`queued → running → succeeded/failed/cancelled`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskStatus::Queued => "queued",
            TaskStatus::Running => "running",
            TaskStatus::Succeeded => "succeeded",
            TaskStatus::Failed => "failed",
            TaskStatus::Cancelled => "cancelled",
        }
    }
}

/// 合法流转（对齐 task_service.py:15-21 `_ALLOWED`）。终态无后继。
pub fn allowed_transition(from: TaskStatus, to: TaskStatus) -> bool {
    match from {
        TaskStatus::Queued => matches!(to, TaskStatus::Running | TaskStatus::Cancelled),
        TaskStatus::Running => matches!(
            to,
            TaskStatus::Succeeded | TaskStatus::Failed | TaskStatus::Cancelled
        ),
        TaskStatus::Succeeded | TaskStatus::Failed | TaskStatus::Cancelled => false,
    }
}

/// 登录态枚举（冻结 5 值）—— browser_service.classify_login + schemas。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoginState {
    LoggedIn,
    NotLoggedIn,
    Unknown,
    NoBossPage,
    NoBrowser,
}

impl LoginState {
    pub fn as_str(&self) -> &'static str {
        match self {
            LoginState::LoggedIn => "logged_in",
            LoginState::NotLoggedIn => "not_logged_in",
            LoginState::Unknown => "unknown",
            LoginState::NoBossPage => "no_boss_page",
            LoginState::NoBrowser => "no_browser",
        }
    }
}

/// POST /api/apply 请求体。dry 默认 true、confirm 默认 false（红线）。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApplyRequest {
    pub profile: String,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default = "default_dry")]
    pub dry: bool,
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub job_ids: Option<Vec<i64>>,
}

fn default_limit() -> i64 { 12 }
fn default_dry() -> bool { true }

/// 任务创建响应。`id` 为 task id（冻结签名 §3.3.6）。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskCreated {
    pub id: String,
    /// 兼容前端 `task_id` 字段（schemas.py TaskCreated.task_id）。
    pub task_id: String,
}

impl TaskCreated {
    pub fn new(id: impl Into<String>) -> Self {
        let id = id.into();
        Self { task_id: id.clone(), id }
    }
}

/// 浏览器登录态（含 confirmed_at，对齐 BrowserStatusOut）。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BrowserStatus {
    pub cdp_ready: bool,
    #[serde(default)]
    pub browser: String,
    #[serde(default)]
    pub zhipin_open: bool,
    pub login_state: LoginState,
    #[serde(default)]
    pub confirmed_at: String,
}

/// 岗位（jobs 表 DTO）。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Job {
    pub id: i64,
    pub profile_key: String,
    pub company: String,
    pub title: String,
    #[serde(default)]
    pub area: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub city: String,
    pub status: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub drop_reason: String,
}

/// 池子状态分布（JobStats）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct JobStats {
    pub pending: i64,
    pub done: i64,
    pub failed: i64,
    pub dropped: i64,
}
