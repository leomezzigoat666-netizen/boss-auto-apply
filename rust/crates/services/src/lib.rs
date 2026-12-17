//! services crate：业务编排、任务状态机、调度、browser 授权、resume 副作用流。
pub mod apply;
pub mod browser;
pub mod collect;
pub mod profile;
pub mod resume;
pub mod scheduler;
pub mod survey;
pub mod task;

use data::Repository;
use engine::CdpClient;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as AsyncMutex;

/// 全局应用上下文：repo / CDP 客户端 / TaskService 共享。
/// Arc<AsyncMutex<CdpClient>> 为所有页面操作的串行点（对齐 tech-design §3.3.1），
/// 用 tokio Mutex 以便 guard 可跨越 .await（CDP 为异步 WS）。
pub struct AppContext {
    pub repo: Arc<Mutex<Repository>>,
    pub cdp: Arc<AsyncMutex<Option<CdpClient>>>,
    pub tasks: Arc<task::TaskService>,
}

impl AppContext {
    pub fn new(repo: Repository) -> Self {
        Self {
            repo: Arc::new(Mutex::new(repo)),
            cdp: Arc::new(AsyncMutex::new(None)),
            tasks: Arc::new(task::TaskService::new()),
        }
    }
}

pub use browser::{classify_login, confirm_login, find_browser, launch, status};
pub use scheduler::Scheduler;
