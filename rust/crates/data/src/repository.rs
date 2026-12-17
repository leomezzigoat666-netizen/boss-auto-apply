//! 参数化仓储层：所有 SQL 100% 参数化，禁止字符串拼接值（sql-standard S1）。
//! 去重键口径与 run_all.job_key 完全一致（复用 contract::keys）。
//! `write_record_with_job_status` 为单事务（BEGIN→写 records+改 jobs.status→commit，异常 rollback）。
use crate::db;
use contract::keys::{job_key, title_norm};
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde_json::{json, Value as Json};
use std::collections::HashSet;

fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn jdump(v: &Json) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "{}".to_string())
}

fn jload(text: &str, default: Json) -> Json {
    serde_json::from_str(text).unwrap_or(default)
}

fn row_json(r: &Row, cols: &[&str]) -> Json {
    let mut m = serde_json::Map::new();
    for c in cols {
        let idx = r.as_ref().column_index(*c).ok();
        let v = match idx.and_then(|i| r.get::<_, Value>(i).ok()) {
            Some(Value::Null) | None => Json::Null,
            Some(Value::Integer(n)) => json!(n),
            Some(Value::Real(f)) => json!(f),
            Some(Value::Text(s)) => json!(s),
            Some(Value::Blob(b)) => json!(b),
        };
        m.insert((*c).to_string(), v);
    }
    Json::Object(m)
}

/// 仓储：持有单个 SQLite 连接（调用方用 Arc<Mutex<Repository>> 串行化）。
pub struct Repository {
    conn: Connection,
}

impl Repository {
    pub fn open() -> rusqlite::Result<Self> {
        Ok(Self { conn: db::open_connection()? })
    }

    // ---------------- profiles ----------------
    pub fn list_profiles(&self) -> rusqlite::Result<Json> {
        let cols = ["key", "label", "is_current", "created_at", "updated_at"];
        let mut stmt = self.conn.prepare(
            "SELECT key,label,is_current,created_at,updated_at FROM profiles ORDER BY key",
        )?;
        let rows = stmt.query_map([], |r| Ok(row_json(r, &cols)))?;
        let mut out = Vec::new();
        for r in rows { out.push(r?); }
        Ok(Json::Array(out))
    }

    pub fn get_profile(&self, key: &str) -> rusqlite::Result<Option<Json>> {
        let cols = ["key", "label", "data", "is_current"];
        let mut stmt = self.conn.prepare("SELECT key,label,data,is_current FROM profiles WHERE key=?1")?;
        let found: Option<Json> = stmt.query_row(params![key], |r| {
            let mut d = row_json(r, &cols);
            if let Some(obj) = d.as_object_mut() {
                let raw = obj.get("data").and_then(|v| v.as_str()).unwrap_or("{}").to_string();
                obj.insert("data".into(), jload(&raw, json!({})));
            }
            Ok(d)
        }).optional()?;
        Ok(found)
    }

    pub fn upsert_profile(&self, key: &str, label: &str, data: &Json) -> rusqlite::Result<Json> {
        self.conn.execute(
            "INSERT INTO profiles(key,label,data,is_current,updated_at) VALUES(?1,?2,?3,0,datetime('now')) \
             ON CONFLICT(key) DO UPDATE SET label=excluded.label, data=excluded.data, updated_at=datetime('now')",
            params![key, label, jdump(data)],
        )?;
        self.get_profile(key).map(|o| o.unwrap_or_else(|| json!({"key": key})))
    }

    pub fn delete_profile(&self, key: &str) -> rusqlite::Result<bool> {
        Ok(self.conn.execute("DELETE FROM profiles WHERE key=?1", params![key])? > 0)
    }

    /// 单事务：先清零再置目标，保证 is_current 唯一部分索引。
    pub fn activate_profile(&self, key: &str) -> rusqlite::Result<bool> {
        self.conn.execute_batch("BEGIN")?;
        let result = (|| -> rusqlite::Result<bool> {
            self.conn.execute("UPDATE profiles SET is_current=0 WHERE is_current=1", [])?;
            let n = self.conn.execute(
                "UPDATE profiles SET is_current=1, updated_at=datetime('now') WHERE key=?1",
                params![key],
            )?;
            Ok(n > 0)
        })();
        match result {
            Ok(v) => { self.conn.execute_batch("COMMIT")?; Ok(v) }
            Err(e) => { let _ = self.conn.execute_batch("ROLLBACK"); Err(e) }
        }
    }

    pub fn current_profile(&self) -> rusqlite::Result<Option<String>> {
        self.conn.query_row(
            "SELECT key FROM profiles WHERE is_current=1 LIMIT 1", [],
            |r| r.get::<_, String>(0),
        ).optional()
    }

    // ---------------- jobs ----------------
    pub fn upsert_job(
        &self, profile_key: &str, company: &str, title: &str,
        area: &str, url: &str, city: &str, status: &str, result: &str, drop_reason: &str,
    ) -> rusqlite::Result<i64> {
        let (c, tnorm) = job_key(company, title);
        self.conn.execute(
            "INSERT INTO jobs(profile_key,company,title,title_norm,area,url,city,status,result,drop_reason) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) \
             ON CONFLICT(profile_key,company,title_norm) DO UPDATE SET \
             area=excluded.area, url=excluded.url, city=excluded.city, status=excluded.status, \
             result=excluded.result, drop_reason=excluded.drop_reason, updated_at=datetime('now')",
            params![profile_key, c, title, tnorm, area, url, city, status, result, drop_reason],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn mark_job(&self, job_id: i64, status: &str, result: &str, drop_reason: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE jobs SET status=?1, result=?2, drop_reason=?3, updated_at=datetime('now') WHERE id=?4",
            params![status, result, drop_reason, job_id],
        )?;
        Ok(())
    }

    /// 明确字段列表（禁 SELECT *）；status 非法返回错误；limit 夹 1..100。
    pub fn list_jobs(&self, profile: Option<&str>, status: Option<&str>, limit: i64, offset: i64)
        -> rusqlite::Result<Json>
    {
        const VALID_STATUS: [&str; 4] = ["pending", "done", "failed", "dropped"];
        if let Some(s) = status {
            if !VALID_STATUS.contains(&s) {
                return Err(rusqlite::Error::InvalidQuery);
            }
        }
        let limit = limit.clamp(1, 100);
        let offset = offset.max(0);
        let mut sql = String::from(
            "SELECT id,profile_key,company,title,title_norm,area,url,city,status,result,drop_reason,created_at,updated_at FROM jobs",
        );
        let mut vals: Vec<Value> = Vec::new();
        if let Some(p) = profile {
            sql.push_str(" WHERE profile_key=?");
            vals.push(Value::Text(p.to_string()));
        }
        if let Some(s) = status {
            if profile.is_some() { sql.push_str(" AND status=?"); }
            else { sql.push_str(" WHERE status=?"); }
            vals.push(Value::Text(s.to_string()));
        }
        sql.push_str(" ORDER BY id DESC LIMIT ? OFFSET ?");
        vals.push(Value::Integer(limit));
        vals.push(Value::Integer(offset));
        let cols = ["id","profile_key","company","title","title_norm","area","url","city","status","result","drop_reason","created_at","updated_at"];
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(vals), |r| Ok(row_json(r, &cols)))?;
        let mut out = Vec::new();
        for r in rows { out.push(r?); }
        Ok(Json::Array(out))
    }

    pub fn job_stats(&self, profile: Option<&str>) -> rusqlite::Result<Json> {
        let mut stat = serde_json::Map::new();
        for s in ["pending", "done", "failed", "dropped"] { stat.insert(s.into(), json!(0)); }
        let (sql, vals): (String, Vec<Value>) = if let Some(p) = profile {
            ("SELECT status, COUNT(*) AS n FROM jobs WHERE profile_key=? GROUP BY status".into(),
             vec![Value::Text(p.to_string())])
        } else {
            ("SELECT status, COUNT(*) AS n FROM jobs GROUP BY status".into(), vec![])
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(vals), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
        for r in rows {
            let (s, n) = r?;
            stat.insert(s, json!(n));
        }
        Ok(Json::Object(stat))
    }

    /// 取 pending 且不在 done_keys 的岗位（单条 SQL，不在循环里查库）。
    pub fn pending_jobs(&self, profile_key: &str, done: &HashSet<(String, String)>, limit: i64)
        -> rusqlite::Result<Vec<Json>>
    {
        let cols = ["id","profile_key","company","title","area","url","city"];
        let mut stmt = self.conn.prepare(
            "SELECT id,profile_key,company,title,area,url,city FROM jobs \
             WHERE profile_key=?1 AND status='pending' ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![profile_key, limit * 3 + 50], |r| Ok(row_json(r, &cols)))?;
        let mut out = Vec::new();
        for r in rows {
            let j = r?;
            let company = j.get("company").and_then(|v| v.as_str()).unwrap_or("");
            let title = j.get("title").and_then(|v| v.as_str()).unwrap_or("");
            if done.contains(&job_key(company, title)) { continue; }
            out.push(j);
            if out.len() as i64 >= limit { break; }
        }
        Ok(out)
    }

    /// 单事务：写 records 并把 jobs.status 置 done/failed，异常均回滚。
    pub fn write_record_with_job_status(
        &self, profile_key: &str, title: &str, card_title: &str, company: &str,
        url: &str, ok: bool, result: &str, job_id: Option<i64>,
    ) -> rusqlite::Result<()> {
        self.conn.execute_batch("BEGIN")?;
        let result = (|| -> rusqlite::Result<()> {
            self.conn.execute(
                "INSERT INTO records(ts,profile_key,title,card_title,company,url,ok,result) \
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![now_str(), profile_key, title, card_title, company, url, if ok {1} else {0}, result],
            )?;
            if let Some(jid) = job_id {
                let short: String = result.chars().take(200).collect();
                self.conn.execute(
                    "UPDATE jobs SET status=?1, result=?2, updated_at=datetime('now') WHERE id=?3",
                    params![if ok {"done"} else {"failed"}, short, jid],
                )?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => { self.conn.execute_batch("COMMIT")?; Ok(()) }
            Err(e) => { let _ = self.conn.execute_batch("ROLLBACK"); Err(e) }
        }
    }

    /// 已送达去重键集合；ok=1 仅认 sent。
    pub fn get_done_keys(&self, profile: Option<&str>) -> rusqlite::Result<HashSet<(String, String)>> {
        let (sql, vals): (String, Vec<Value>) = if let Some(p) = profile {
            ("SELECT company,card_title,title FROM records WHERE ok=1 AND profile_key=?".into(),
             vec![Value::Text(p.to_string())])
        } else {
            ("SELECT company,card_title,title FROM records WHERE ok=1".into(), vec![])
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(vals), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        let mut out = HashSet::new();
        for r in rows {
            let (company, card, title) = r?;
            out.insert(job_key(&company, if card.is_empty() { &title } else { &card }));
        }
        Ok(out)
    }

    // ---------------- used_greetings ----------------
    pub fn add_greeting(&self, text: &str) -> bool {
        if text.is_empty() { return false; }
        self.conn.execute("INSERT OR IGNORE INTO used_greetings(text) VALUES(?1)", params![text]).is_ok()
    }
    pub fn greeting_exists(&self, text: &str) -> bool {
        self.conn.query_row("SELECT 1 FROM used_greetings WHERE text=?1 LIMIT 1", params![text], |_| Ok(()))
            .optional().ok().flatten().is_some()
    }
    pub fn load_greetings(&self) -> Vec<String> {
        let mut stmt = match self.conn.prepare("SELECT text FROM used_greetings") { Ok(s) => s, Err(_) => return vec![] };
        let result = match stmt.query_map([], |r| r.get::<_, String>(0)) {
            Ok(rows) => rows.filter_map(|r| r.ok()).collect(),
            Err(_) => vec![],
        };
        result
    }
    pub fn trim_greetings(&self, keep: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM used_greetings WHERE id NOT IN (SELECT id FROM used_greetings ORDER BY id DESC LIMIT ?1)",
            params![keep],
        )?;
        Ok(())
    }

    // ---------------- tasks ----------------
    pub fn create_task(&self, task_id: &str, kind: &str, profile_key: &str, params_json: &Json) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO tasks(id,type,profile_key,params,status) VALUES(?1,?2,?3,?4,'queued')",
            rusqlite::params![task_id, kind, profile_key, jdump(params_json)],
        )?;
        Ok(())
    }
    pub fn get_task(&self, task_id: &str) -> rusqlite::Result<Option<Json>> {
        // CR-005：显式字段列表（sql-standard S3 禁 SELECT *）。
        let cols = ["id","type","profile_key","params","status","progress","total","started","finished","log_path","result","error"];
        let mut stmt = self.conn.prepare(
            "SELECT id,type,profile_key,params,status,progress,total,started,finished,log_path,result,error \
             FROM tasks WHERE id=?1")?;
        let found: Option<Json> = stmt.query_row(params![task_id], |r| {
            let mut d = row_json(r, &cols);
            if let Some(obj) = d.as_object_mut() {
                for k in ["params", "result"] {
                    let raw = obj.get(k).and_then(|v| v.as_str()).unwrap_or("{}").to_string();
                    obj.insert(k.into(), jload(&raw, json!({})));
                }
            }
            Ok(d)
        }).optional()?;
        Ok(found)
    }
    /// 动态列来自固定白名单（sql-standard S1）；值全部参数化。
    pub fn update_task(&self, task_id: &str, fields: &[(String, Json)]) -> rusqlite::Result<()> {
        const ALLOWED: [&str; 9] = ["status","progress","total","started","finished","log_path","result","error","params"];
        let mut sets: Vec<String> = Vec::new();
        let mut vals: Vec<Value> = Vec::new();
        for (k, v) in fields {
            if !ALLOWED.contains(&k.as_str()) { continue; }
            let val = if k == "result" || k == "params" {
                Value::Text(jdump(v))
            } else {
                match v {
                    Json::String(s) => Value::Text(s.clone()),
                    Json::Number(n) => Value::Integer(n.as_i64().unwrap_or(0)),
                    Json::Null => Value::Null,
                    other => Value::Text(jdump(other)),
                }
            };
            sets.push(format!("{}=?", k));
            vals.push(val);
        }
        if sets.is_empty() { return Ok(()); }
        vals.push(Value::Text(task_id.to_string()));
        let sql = format!("UPDATE tasks SET {} WHERE id=?", sets.join(","));
        self.conn.execute(&sql, params_from_iter(vals))?;
        Ok(())
    }
    pub fn list_tasks(&self, limit: i64, offset: i64) -> rusqlite::Result<Json> {
        let cols = ["id","type","profile_key","status","progress","total","started","finished","log_path","error"];
        let mut stmt = self.conn.prepare(
            "SELECT id,type,profile_key,status,progress,total,started,finished,log_path,error \
             FROM tasks ORDER BY rowid DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1,100), offset.max(0)], |r| Ok(row_json(r, &cols)))?;
        let mut out = Vec::new();
        for r in rows { out.push(r?); }
        Ok(Json::Array(out))
    }

    // ---------------- research ----------------
    pub fn save_research(&self, profile_key: &str, family: &str, payload: &Json) -> rusqlite::Result<i64> {
        let g = |k: &str| payload.get(k).cloned().unwrap_or(json!(null));
        let sampled_val = g("sampled_at");
        let sampled = sampled_val.as_str().unwrap_or("");
        let keywords = jdump(payload.get("keywords").unwrap_or(&json!([])));
        let size = g("sample_size").as_i64().unwrap_or(0);
        let stats = jdump(payload.get("stats").unwrap_or(&json!([])));
        let samples = jdump(payload.get("samples").unwrap_or(&json!([])));
        self.conn.execute(
            "INSERT INTO research(profile_key,family,sampled_at,keywords,sample_size,stats,samples) \
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![profile_key, family, sampled, keywords, size, stats, samples],
        )?;
        Ok(self.conn.last_insert_rowid())
    }
    pub fn list_research(&self, profile: Option<&str>) -> rusqlite::Result<Json> {
        let cols = ["id","profile_key","family","sampled_at","sample_size"];
        let (sql, vals): (String, Vec<Value>) = if let Some(p) = profile {
            ("SELECT id,profile_key,family,sampled_at,sample_size FROM research WHERE profile_key=? ORDER BY id DESC".into(),
             vec![Value::Text(p.to_string())])
        } else {
            ("SELECT id,profile_key,family,sampled_at,sample_size FROM research ORDER BY id DESC".into(), vec![])
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(vals), |r| Ok(row_json(r, &cols)))?;
        let mut out = Vec::new();
        for r in rows { out.push(r?); }
        Ok(Json::Array(out))
    }
    pub fn get_research(&self, id: i64) -> rusqlite::Result<Option<Json>> {
        // CR-005：显式字段列表（sql-standard S3 禁 SELECT *）。
        let cols = ["id","profile_key","family","sampled_at","keywords","sample_size","stats","samples"];
        let mut stmt = self.conn.prepare(
            "SELECT id,profile_key,family,sampled_at,keywords,sample_size,stats,samples \
             FROM research WHERE id=?1")?;
        let found: Option<Json> = stmt.query_row(params![id], |r| {
            let mut d = row_json(r, &cols);
            if let Some(obj) = d.as_object_mut() {
                for k in ["keywords", "stats", "samples"] {
                    let raw = obj.get(k).and_then(|v| v.as_str()).unwrap_or("[]").to_string();
                    obj.insert(k.into(), jload(&raw, json!([])));
                }
            }
            Ok(d)
        }).optional()?;
        Ok(found)
    }

    // ---------------- settings ----------------
    pub fn get_setting(&self, key: &str, default: &str) -> String {
        self.conn.query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get::<_, String>(0))
            .optional().ok().flatten().unwrap_or_else(|| default.to_string())
    }
    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// 供迁移/测试访问 title_norm（复用 contract，禁止第二份实现）。
    pub fn normalize_title(&self, t: &str) -> String { title_norm(t) }
}
