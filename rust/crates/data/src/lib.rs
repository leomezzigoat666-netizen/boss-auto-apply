//! data crate：rusqlite 连接、schema、migrate、repository（唯一写库处）。
pub mod db;
pub mod migrate;
pub mod repository;

pub use db::{ensure_dirs, init_db};
pub use migrate::migrate_all;
pub use repository::Repository;
