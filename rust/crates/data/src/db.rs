//! SQLite 连接与路径管理（对齐 server/config.py + server/data/db.py）。
//! DATA_ROOT 由 BOSS_DATA_DIR 覆盖，否则 %LOCALAPPDATA%\BossWorkstation。
//! PRAGMA: journal_mode=WAL / busy_timeout=5000 / foreign_keys=ON。
use rusqlite::Connection;
use std::path::PathBuf;

/// 解析数据根目录（冻结口径）。
pub fn data_root() -> PathBuf {
    if let Ok(env) = std::env::var("BOSS_DATA_DIR") {
        if !env.is_empty() {
            return PathBuf::from(env);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.is_empty() {
                return PathBuf::from(local).join("BossWorkstation");
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            return PathBuf::from(home).join("BossWorkstation");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".boss-workstation");
        }
    }
    PathBuf::from("BossWorkstation")
}

pub fn data_dir() -> PathBuf { data_root().join("data") }
pub fn db_path() -> PathBuf { data_dir().join("workstation.db") }
pub fn reports_dir() -> PathBuf { data_root().join("reports") }
pub fn task_logs_dir() -> PathBuf { reports_dir().join("tasks") }
pub fn profiles_dir() -> PathBuf { data_root().join("profiles") }
pub fn chrome_profile_dir() -> PathBuf { data_root().join("_chrome_prof") }

/// 建连接并设 PRAGMA（幂等初始化）。
pub fn open_connection() -> rusqlite::Result<Connection> {
    let path = db_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let conn = Connection::open(&path)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;\
         PRAGMA busy_timeout=5000;\
         PRAGMA foreign_keys=ON;",
    )?;
    Ok(conn)
}

/// 执行 schema.sql 建表（幂等）。逐字来自 server/data/schema.sql。
pub fn init_db() -> rusqlite::Result<()> {
    let conn = open_connection()?;
    conn.execute_batch(include_str!("schema.sql"))?;
    Ok(())
}

/// 确保运行期目录存在。
pub fn ensure_dirs() {
    for d in [data_dir(), reports_dir(), task_logs_dir(), profiles_dir()] {
        let _ = std::fs::create_dir_all(d);
    }
}
