-- boss-workstation SQLite 建表脚本（唯一事实来源）
-- 全部查询在 repository.py 中 100% 参数化；本文件仅含 DDL，无数据值拼接。
-- 遵循 sql-standard：每表主键、NOT NULL + DEFAULT、合理索引、大字段不滥用。

PRAGMA foreign_keys = ON;

-- profile 完整配置以 JSON 存 data；仅一个 is_current=1
CREATE TABLE IF NOT EXISTS profiles (
    key         TEXT PRIMARY KEY,
    label       TEXT NOT NULL DEFAULT '',
    data        TEXT NOT NULL DEFAULT '{}',
    is_current  INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at  TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_profiles_current ON profiles(is_current) WHERE is_current = 1;

-- 岗位池；去重键 UNIQUE(profile_key, company, title_norm)
-- title_norm = re.sub(r"\s+", "", title)，company = strip(company)，与 run_all.job_key 完全一致
CREATE TABLE IF NOT EXISTS jobs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_key TEXT NOT NULL DEFAULT '',
    company     TEXT NOT NULL DEFAULT '',
    title       TEXT NOT NULL DEFAULT '',
    title_norm  TEXT NOT NULL DEFAULT '',
    area        TEXT NOT NULL DEFAULT '',
    url         TEXT NOT NULL DEFAULT '',
    city        TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL DEFAULT 'pending',
    result      TEXT NOT NULL DEFAULT '',
    drop_reason TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(profile_key, company, title_norm)
);
CREATE INDEX IF NOT EXISTS idx_jobs_profile_status ON jobs(profile_key, status);
CREATE INDEX IF NOT EXISTS idx_jobs_status ON jobs(status);

-- 一次投递事实；ok=1 仅认 send_text 返回以 sent 开头
CREATE TABLE IF NOT EXISTS records (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    ts          TEXT NOT NULL DEFAULT (datetime('now')),
    profile_key TEXT NOT NULL DEFAULT '',
    title       TEXT NOT NULL DEFAULT '',
    card_title  TEXT NOT NULL DEFAULT '',
    company     TEXT NOT NULL DEFAULT '',
    url         TEXT NOT NULL DEFAULT '',
    ok          INTEGER NOT NULL DEFAULT 0,
    result      TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_records_profile ON records(profile_key);
CREATE INDEX IF NOT EXISTS idx_records_ts ON records(ts);

-- 任务状态机 queued→running→succeeded/failed/cancelled
CREATE TABLE IF NOT EXISTS tasks (
    id          TEXT PRIMARY KEY,
    type        TEXT NOT NULL DEFAULT '',
    profile_key TEXT NOT NULL DEFAULT '',
    params      TEXT NOT NULL DEFAULT '{}',
    status      TEXT NOT NULL DEFAULT 'queued',
    progress    INTEGER NOT NULL DEFAULT 0,
    total       INTEGER NOT NULL DEFAULT 0,
    started     TEXT,
    finished    TEXT,
    log_path    TEXT NOT NULL DEFAULT '',
    result      TEXT NOT NULL DEFAULT '{}',
    error       TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);

-- 话术去重，保留最近 500 条
CREATE TABLE IF NOT EXISTS used_greetings (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    text        TEXT NOT NULL UNIQUE,
    created_at  TEXT NOT NULL DEFAULT (datetime('now'))
);

-- JD 调研结果
CREATE TABLE IF NOT EXISTS research (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_key TEXT NOT NULL DEFAULT '',
    family      TEXT NOT NULL DEFAULT '',
    sampled_at  TEXT NOT NULL DEFAULT (datetime('now')),
    keywords    TEXT NOT NULL DEFAULT '[]',
    sample_size INTEGER NOT NULL DEFAULT 0,
    stats       TEXT NOT NULL DEFAULT '[]',
    samples     TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX IF NOT EXISTS idx_research_profile ON research(profile_key);

-- 全局开关（如 dry_run_default、调度配置）
CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL DEFAULT ''
);
