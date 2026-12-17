//! tao 窗口 + wry WebView：无地址栏窗口加载 http://127.0.0.1:8765。
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::Icon;
use wry::webview::WebViewBuilder;

const APP_URL: &str = "http://127.0.0.1:8765";
const RESUME_OPEN_PREFIX: &str = "open_resume_file:";

/// 解析桌面 IPC 打开简历请求：仅接受无路径分隔符、.. 与控制字符的岗位族 key。
fn parse_open_request(msg: &str) -> Option<&str> {
    let key = msg.strip_prefix(RESUME_OPEN_PREFIX)?;
    if key.is_empty()
        || key.contains('/')
        || key.contains('\\')
        || key.contains("..")
        || key.chars().any(|c| c.is_control())
    {
        return None;
    }
    Some(key)
}

/// 用系统默认 PDF 阅读器打开本地简历（Windows 下 cmd start，不弹控制台）。
fn open_resume_pdf(key: &str) {
    let path = data::db::reports_dir().join(format!("resume_{}.pdf", key));
    if !path.is_file() {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
    }
}

/// 构建期由 build.rs 从 packaging/BossWorkstation.ico 解码生成的 32x32 RGBA 常量。
mod icon_rgba {
    include!(concat!(env!("OUT_DIR"), "/icon_rgba.rs"));
}

fn app_icon() -> Option<Icon> {
    Icon::from_rgba(
        icon_rgba::ICON_RGBA.to_vec(),
        icon_rgba::ICON_WIDTH,
        icon_rgba::ICON_HEIGHT,
    )
    .ok()
}

/// 创建事件循环与 WebView 窗口并阻塞运行。
pub fn run_window() {
    let event_loop = EventLoop::new();
    let icon = app_icon();
    let builder = tao::window::WindowBuilder::new()
        .with_title("AutoToBoss")
        .with_inner_size(tao::dpi::LogicalSize::new(1280, 860))
        .with_window_icon(icon.clone());
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_taskbar_icon(icon)
    };
    let window = builder.build(&event_loop).expect("failed to build window");

    let _webview = WebViewBuilder::new(window)
        .expect("failed to build webview")
        .with_ipc_handler(|_window, msg| {
            if let Some(key) = parse_open_request(&msg) {
                open_resume_pdf(key);
            }
        })
        .with_url(APP_URL)
        .expect("failed to set url")
        .build();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        // 点 X / Alt+F4：退出事件循环并结束进程（含内嵌服务线程）。
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_open_request_accepts_safe_keys_and_rejects_paths() {
        assert_eq!(parse_open_request("open_resume_file:example"), Some("example"));
        assert_eq!(parse_open_request("open_resume_file:a_b-1"), Some("a_b-1"));
        assert_eq!(parse_open_request("open_resume_file:岗位"), Some("岗位"));
        assert_eq!(parse_open_request("open_resume_file:"), None);
        assert_eq!(parse_open_request("open_resume_file:../x"), None);
        assert_eq!(parse_open_request("open_resume_file:a/b"), None);
        assert_eq!(parse_open_request("open_resume_file:a\\b"), None);
        assert_eq!(parse_open_request("open_resume_file:a\nb"), None);
        assert_eq!(parse_open_request("other:example"), None);
    }
}
