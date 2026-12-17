//! dev 模式入口：init_db→migrate_all→scheduler.start→axum::serve(127.0.0.1:8765)。
#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().init();
    if let Err(e) = api::run_server().await {
        eprintln!("server error: {}", e);
        std::process::exit(1);
    }
}
