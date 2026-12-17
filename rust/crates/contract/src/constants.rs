//! 冻结的红线常量（tech-design §3.3.6）。值来自 0.2.0.0 config.py / run_all.py，
//! 任何 crate 直接引用，禁止重定义。

/// 搜索间隔（秒）—— run_all.py:85 / config.SEARCH_THROTTLE_SEC。
pub const THROTTLE_SEARCH: f64 = 0.5;
/// 投递间隔（秒）—— run_all.py:153 / config.APPLY_THROTTLE_SEC。
pub const THROTTLE_APPLY: f64 = 0.8;
/// 连续失败中止阈值 —— run_all.py:150 / config.MAX_CONSECUTIVE_FAILS。
pub const MAX_CONSECUTIVE_FAILS: usize = 4;
/// 成功判据前缀 —— boss.py:227 `res.startswith("sent")`。
pub const SENT_PREFIX: &str = "sent";
/// 服务端口（仅绑定 127.0.0.1）—— config.PORT。
pub const HTTP_PORT: u16 = 8765;
/// 本机调试浏览器端口 —— browser_service.BROWSER_PORT。
pub const CDP_PORT: u16 = 9222;
/// 前端 BASE（冻结）—— web/src/api/client.ts:9。
pub const BASE: &str = "http://127.0.0.1:8765/api";
/// 绑定地址（禁止公网监听）—— config.HOST。
pub const HOST: &str = "127.0.0.1";
/// 话术长度上限 —— pipeline.make_greeting limit=150。
pub const GREETING_LIMIT: usize = 150;
/// 调度扫描间隔（秒）—— scheduler.SCAN_INTERVAL。
pub const SCHEDULER_INTERVAL_SECS: u64 = 5;
/// used_greetings 保留最近条数 —— config.USED_GREETINGS_KEEP。
pub const USED_GREETINGS_KEEP: usize = 500;
/// 版本（0.1.1.1）—— config.VERSION。
pub const VERSION: &str = "0.1.1.1";
