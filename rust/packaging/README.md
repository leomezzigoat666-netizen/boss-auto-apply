---
task_id: rust-refactor
stage: TASK-03
author: 开发工程师
date: 2026-12-17
run_mode: auto
---

# Rust 版发布构建说明

## 前置条件
- Windows 10/11 x64
- Visual Studio 2022 Build Tools + Windows SDK 10.0.26100.0（Q-05：已实测就绪）
- WebView2 Runtime（缺失时自动降级 `--app` / 默认浏览器）
- Rust 工具链 1.100.1（cargo/rustc）

## 构建
```powershell
.\rust\packaging\build_release.ps1
```
脚本使用 cargo 绝对路径 `C:\Users\19523\.cargo\bin\cargo.exe`（当前会话 PATH 未刷新），
执行 `cargo build --release -p desktop`；`profile.release` 开启 strip/lto/codegen-units=1/opt-level="z"，
产出 `rust/target/release/AutoToBoss.exe`。

## 运行
双击 `AutoToBoss.exe`：探测本机 8765 健康，未起则启动内嵌 axum 服务并开 wry 窗口；
已健康则只开窗（单实例）。服务仅绑定 `127.0.0.1:8765`，无公网监听。

## Q-06 签名
对外分发前评估 Authenticode 签名（SmartScreen 提示），由用户决定是否采购证书；不阻塞离线开发。

## Q-07 体积/启动实测
- 体积：`Get-Item AutoToBoss.exe | Select Length`（阈值草案 ≤20MB）。
- 冷启动：双击到界面可见的耗时（阈值草案 ≤2s）。
- 二者为草案阈值，验收时显式标注依据。

## 回滚
Python 版（`dist/AutoToBoss.exe` + `server/` + `src/` + `cdp.cjs`）冻结归档保留；
发现契约偏差可恢复 Python 版为默认交付物。
