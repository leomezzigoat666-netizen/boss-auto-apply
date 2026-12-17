//! HTTP handlers：按 10 组薄封装调用 services（api 不直接操作 CDP）。
pub mod apply;
pub mod browser;
pub mod jobs;
pub mod logs;
pub mod profiles;
pub mod resume;
pub mod scheduler;
pub mod survey;
pub mod system;
pub mod tasks;
