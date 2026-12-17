//! 降级策略：WebView2 不可用 → 系统 Chrome/Edge --app → 默认浏览器。
use std::path::PathBuf;
use std::process::Command;

const APP_URL: &str = "http://127.0.0.1:8765";

/// Windows：GUI 子系统进程启动控制台子程序（reg/cmd）时禁止弹出控制台窗口。
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn browser_candidates() -> Vec<PathBuf> {
    let mut v = vec![
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(&local).join(r"Google\Chrome\Application\chrome.exe"));
        v.push(PathBuf::from(&local).join(r"Microsoft\Edge\Application\msedge.exe"));
    }
    v
}

/// 检测 WebView2 Runtime 是否可用（Windows 注册表 App Paths / 常见安装路径）。
pub fn webview2_available() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // 通过 reg 查询 WebView2 Runtime（EBWebView 注册表项）。
        let out = Command::new("reg")
            .args([
                "query", r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out { if o.status.success() { return true; } }
        let out2 = Command::new("reg")
            .args([
                "query", r"HKCU\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        return matches!(out2, Ok(o) if o.status.success());
    }
    #[cfg(not(windows))]
    { false }
}

/// WebView2 缺失时的降级：--app 独立窗口 → 默认浏览器。
pub fn fallback_open() {
    if let Some(exe) = browser_candidates().into_iter().find(|p| p.is_file()) {
        let _ = Command::new(exe).args(["--app", APP_URL]).spawn();
        return;
    }
    // 最后兜底：默认浏览器。
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("cmd")
            .args(["/C", "start", "", APP_URL])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(APP_URL).spawn();
    }
}
