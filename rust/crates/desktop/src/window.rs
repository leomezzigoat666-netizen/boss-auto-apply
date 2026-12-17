//! tao 窗口 + wry WebView：无地址栏窗口加载 http://127.0.0.1:8765。
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use wry::webview::WebViewBuilder;

const APP_URL: &str = "http://127.0.0.1:8765";

/// 创建事件循环与 WebView 窗口并阻塞运行。
pub fn run_window() {
    let event_loop = EventLoop::new();
    let window = tao::window::WindowBuilder::new()
        .with_title("AutoToBoss")
        .with_inner_size(tao::dpi::LogicalSize::new(1280, 860))
        .build(&event_loop)
        .expect("failed to build window");

    let _webview = WebViewBuilder::new(window)
        .expect("failed to build webview")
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
