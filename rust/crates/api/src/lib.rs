//! api crate：33 端点路由、错误映射、utoipa、启动 lifespan（含 dev 模式 bin）。
pub mod error;
pub mod handlers;
pub mod router;
pub mod state;
pub mod static_files;

pub use router::{router, ENDPOINTS};
pub use state::AppState;

use contract::constants::{HOST, HTTP_PORT};
use services::{AppContext, Scheduler};
use std::net::SocketAddr;
use std::sync::Arc;

/// 应用初始化：init_db → migrate_all → 注册执行器（幂等）→ scheduler.start。
pub fn bootstrap() -> Result<(AppState, Arc<AppContext>, Arc<Scheduler>), String> {
    data::ensure_dirs();
    data::init_db().map_err(|e| format!("init_db: {}", e))?;
    let repo = data::Repository::open().map_err(|e| format!("open repo: {}", e))?;
    let _ = data::migrate_all(&repo);
    let ctx = Arc::new(AppContext::new(repo));
    // 执行器一次性注册（幂等，防 CR-002）；参数全部经 params 传递。
    ctx.tasks.register("collect", services::collect::executor());
    ctx.tasks.register("drain", services::apply::executor());
    ctx.tasks.register("survey", services::survey::executor());
    ctx.tasks.register("resume_sync", services::resume::sync_executor());
    ctx.tasks.register("projects_sync", services::resume::projects_sync_executor());
    let scheduler = Arc::new(Scheduler::new());
    scheduler.start(ctx.clone());
    let state = AppState::new(ctx.clone(), scheduler.clone());
    Ok((state, ctx, scheduler))
}

/// run_server：仅绑定 127.0.0.1:HTTP_PORT(8765)，无公网监听配置。
pub async fn run_server() -> Result<(), String> {
    let (state, _ctx, _scheduler) = bootstrap()?;
    let addr = SocketAddr::from(([127, 0, 0, 1], HTTP_PORT));
    let app = router(state);
    tracing::info!("listening on http://{}:{}", HOST, HTTP_PORT);
    let listener = tokio::net::TcpListener::bind(addr).await
        .map_err(|e| format!("bind {}:{}: {}", HOST, HTTP_PORT, e))?;
    axum::serve(listener, app).await.map_err(|e| format!("serve: {}", e))
}
