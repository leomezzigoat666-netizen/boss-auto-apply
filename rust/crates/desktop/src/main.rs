#![cfg_attr(windows, windows_subsystem = "windows")]

//! 生产 bin：启动内嵌 axum 服务（复用 api::run_server，单实例探测 8765 已健康则不重复启动），
//! 随后创建 tao/wry 窗口加载 http://127.0.0.1:8765。不承载业务逻辑。
mod fallback;
mod window;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// 探测 8765 是否已健康（GET /api/health）。
fn health_ok() -> bool {
    let client = match reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_millis(600)).build() { Ok(c) => c, Err(_) => return false };
    match client.get("http://127.0.0.1:8765/api/health").send() {
        Ok(r) => r.status().is_success(),
        Err(_) => false,
    }
}

#[cfg(windows)]
fn redirect_logs() {
    use std::os::windows::io::IntoRawHandle;
    let log = data::db::data_root().join("desktop.log");
    let _ = std::fs::create_dir_all(data::db::data_root());
    if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
        let handle = f.into_raw_handle();
        // 重定向 stdout/stderr 到日志文件（Windows-only）。
        unsafe {
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, handle);
            let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
        }
    }
}

#[cfg(windows)]
use std::os::windows::raw::HANDLE;
#[cfg(windows)]
extern "system" {
    fn SetStdHandle(n_std_handle: u32, handle: HANDLE) -> i32;
}
#[cfg(windows)]
const STD_OUTPUT_HANDLE: u32 = 0xFFFFFFF5;
#[cfg(windows)]
const STD_ERROR_HANDLE: u32 = 0xFFFFFFF4;

#[cfg(not(windows))]
fn redirect_logs() {}

fn main() {
    #[cfg(windows)] { redirect_logs(); }

    let started_by_me = Arc::new(AtomicBool::new(false));
    if !health_ok() {
        // 单实例：未见健康服务则启动内嵌服务（后台 tokio 运行时）。
        let flag = started_by_me.clone();
        std::thread::spawn(move || {
            flag.store(true, Ordering::Relaxed);
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(e) => { eprintln!("runtime error: {}", e); return; }
            };
            if let Err(e) = rt.block_on(api::run_server()) { eprintln!("server error: {}", e); }
        });
        // 等服务就绪（最多 30s）。
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if health_ok() { break; }
        }
    }

    if fallback::webview2_available() {
        window::run_window();
    } else {
        // WebView2 缺失：--app 降级，独占窗口；不阻塞。
        fallback::fallback_open();
        // 降级后无 tao 窗口，主线程驻留（服务在后台线程运行）。
        loop { std::thread::sleep(std::time::Duration::from_secs(3600)); }
    }

    // 关窗：仅停止"自己启动的"服务（本进程退出即停止其后台线程，不误杀外部实例）。
    let _ = started_by_me;
}
