//! data crate 集成测试（TASK-04）。
//!
//! 覆盖 tech-design §六 数据层：write_record_with_job_status 单事务提交/回滚、
//! migrate_all 幂等（pools/profiles/greetings 去重键 + 唯一约束）、upsert_job 去重键、
//! used_greetings 保留最近条数、settings。每个用例使用独立临时 BOSS_DATA_DIR，
//! 绝不触碰用户真实数据目录。

use data::Repository;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

static LOCK: Mutex<()> = Mutex::new(());
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// 建立隔离的临时数据目录（含 db + 目录结构），返回 (串行锁, 根目录)。
fn fresh_root(tag: &str) -> (MutexGuard<'static, ()>, PathBuf) {
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "boss_data_test_{}_{}_{}",
        std::process::id(),
        tag,
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("BOSS_DATA_DIR", &dir);
    data::ensure_dirs();
    data::init_db().unwrap();
    (guard, dir)
}

#[test]
fn upsert_job_dedups_by_job_key() {
    let (_g, _dir) = fresh_root("upsert");
    let repo = Repository::open().unwrap();

    let jid1 = repo
        .upsert_job("p", " 字节 ", "AI  工程师", "", "", "", "pending", "", "")
        .unwrap();
    let jid2 = repo
        .upsert_job("p", "字节", "AI工程师", "", "", "", "done", "ok", "")
        .unwrap();
    assert_eq!(jid1, jid2, "同一去重键 upsert 不应新增行（唯一约束生效）");

    let rows = repo.list_jobs(Some("p"), None, 100, 0).unwrap();
    let arr = rows.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0].get("status").and_then(|v| v.as_str()), Some("done"));
    assert_eq!(arr[0].get("company").and_then(|v| v.as_str()), Some("字节"));
    assert_eq!(
        arr[0].get("title_norm").and_then(|v| v.as_str()),
        Some("AI工程师")
    );
}

#[test]
fn write_record_with_job_status_commits_atomically() {
    let (_g, _dir) = fresh_root("commit");
    let repo = Repository::open().unwrap();
    let jid = repo
        .upsert_job("p", "字节", "AI工程师", "", "", "", "pending", "", "")
        .unwrap();

    repo.write_record_with_job_status(
        "p",
        "AI工程师",
        "AI工程师",
        "字节",
        "http://x",
        true,
        "sent-ok",
        Some(jid),
    )
    .unwrap();

    let rows = repo.list_jobs(Some("p"), None, 100, 0).unwrap();
    assert_eq!(
        rows.as_array().unwrap()[0].get("status").and_then(|v| v.as_str()),
        Some("done")
    );
    let done = repo.get_done_keys(Some("p")).unwrap();
    assert!(done.contains(&("字节".to_string(), "AI工程师".to_string())));

    // records 落库 1 行（通过独立连接只读校验）
    let conn = rusqlite::Connection::open(data::db::db_path()).unwrap();
    let cnt: i64 = conn
        .query_row("SELECT COUNT(*) FROM records", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cnt, 1);
}

#[test]
fn write_record_with_job_status_rolls_back_on_error() {
    let (_g, _dir) = fresh_root("rollback");
    let repo = Repository::open().unwrap();
    let jid = repo
        .upsert_job("p", "字节", "AI工程师", "", "", "", "pending", "", "")
        .unwrap();

    // 注入失败：UPDATE jobs 语句触发 TRIGGER RAISE(ABORT)
    let conn = rusqlite::Connection::open(data::db::db_path()).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER fail_jobs_update BEFORE UPDATE ON jobs \
         BEGIN SELECT RAISE(ABORT, 'simulated db error'); END;",
    )
    .unwrap();

    let res = repo.write_record_with_job_status(
        "p",
        "AI工程师",
        "AI工程师",
        "字节",
        "http://x",
        true,
        "sent-ok",
        Some(jid),
    );
    assert!(res.is_err(), "UPDATE jobs 抛错时整笔事务应失败");

    // 回滚验证：records 未落库，jobs 仍 pending
    let rec_cnt: i64 = conn
        .query_row("SELECT COUNT(*) FROM records", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rec_cnt, 0, "事务回滚后 records 不应有残留行");

    let rows = repo.list_jobs(Some("p"), None, 100, 0).unwrap();
    assert_eq!(
        rows.as_array().unwrap()[0].get("status").and_then(|v| v.as_str()),
        Some("pending"),
        "事务回滚后 jobs.status 应保持 pending"
    );
}

#[test]
fn migrate_all_is_idempotent_and_does_not_import_disk_profiles() {
    let (_g, _dir) = fresh_root("migrate");
    let reports = data::db::reports_dir();
    std::fs::create_dir_all(&reports).unwrap();
    std::fs::write(
        reports.join("pool_ai_app.json"),
        json!({
            "jobs": [
                {"company": " 字节 ", "title": "AI  工程师", "status": "pending"},
                {"company": "腾讯", "title": "后端开发", "status": "done"},
                {"company": "腾讯", "title": "后端 开发", "status": "dropped"}
            ]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        reports.join("used_greetings.json"),
        json!(["话术一", "话术二", "话术一"]).to_string(),
    )
    .unwrap();

    // SQLite 中的岗位族是唯一数据源；磁盘 profiles/*.json 不应导入或覆盖
    let profiles = data::db::profiles_dir();
    std::fs::create_dir_all(&profiles).unwrap();
    std::fs::write(
        profiles.join("p1.json"),
        json!({"key": "p1", "label": "磁盘旧配置"}).to_string(),
    )
    .unwrap();
    let repo = Repository::open().unwrap();
    repo.upsert_profile(
        "p1",
        "数据库配置",
        &json!({"key": "p1", "label": "数据库配置", "queries": ["测试"]}),
    )
    .unwrap();

    // 第一次迁移
    let _c1 = data::migrate_all(&repo);
    let jobs1 = repo.list_jobs(None, None, 100, 0).unwrap().as_array().unwrap().len();
    let greetings1 = repo.load_greetings().len();
    // 第二次迁移（幂等）
    let _c2 = data::migrate_all(&repo);
    let jobs2 = repo.list_jobs(None, None, 100, 0).unwrap().as_array().unwrap().len();
    let greetings2 = repo.load_greetings().len();

    // 3 个 job 中前两条去重后剩 2 条（腾讯 后端开发 == 腾讯 后端 开发）
    assert_eq!(jobs1, 2, "pool 迁移应按 job_key 去重为 2 行");
    assert_eq!(jobs2, jobs1, "重复迁移不应新增 job 行");
    // 话术唯一约束去重为 2 条
    assert_eq!(greetings1, 2);
    assert_eq!(greetings2, greetings1, "重复迁移不应新增话术行");

    // 磁盘 JSON 不导入、不覆盖数据库中的岗位族
    let p = repo.get_profile("p1").unwrap().unwrap();
    assert_eq!(p.get("label").and_then(|v| v.as_str()), Some("数据库配置"));
    let prof_count = repo.list_profiles().unwrap().as_array().unwrap().len();
    assert_eq!(prof_count, 1);
}

#[test]
fn greetings_add_dedup_and_trim() {
    let (_g, _dir) = fresh_root("greetings");
    let repo = Repository::open().unwrap();

    assert!(repo.add_greeting("hello"));
    // 重复话术走 INSERT OR IGNORE：执行不报错，但不应新增行
    assert!(repo.add_greeting("hello"));
    assert!(repo.add_greeting("world"));
    assert!(repo.greeting_exists("hello"));
    assert_eq!(repo.load_greetings().len(), 2, "重复话术应被唯一约束去重");
    assert!(!repo.add_greeting(""), "空话术不写入");

    // 追加 3 条后裁剪保留最近 3 条
    for i in 0..3 {
        repo.add_greeting(&format!("g{i}"));
    }
    repo.trim_greetings(3).unwrap();
    assert_eq!(repo.load_greetings().len(), 3, "trim_greetings 应只保留最近 N 条");
}

#[test]
fn settings_get_set_and_default() {
    let (_g, _dir) = fresh_root("settings");
    let repo = Repository::open().unwrap();
    assert_eq!(repo.get_setting("absent", "fallback"), "fallback");
    repo.set_setting("k", "v1").unwrap();
    assert_eq!(repo.get_setting("absent", "fallback"), "fallback");
    assert_eq!(repo.get_setting("k", "fallback"), "v1");
    repo.set_setting("k", "v2").unwrap();
    assert_eq!(repo.get_setting("k", "fallback"), "v2");
}
