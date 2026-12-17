//! contract crate 纯逻辑契约测试（TASK-04）。
//!
//! 覆盖 tech-design §六 纯逻辑层：红线常量、错误体 `{detail,code}` + 7 码、
//! job_key/title_norm 逐值对齐 Python `run_all.job_key`、状态机合法/非法流转、
//! DTO 默认值与枚举字符串。全部为纯函数断言，无 IO / 无网络 / 无数据库。

use contract::error::{status_for, ApiError, ErrorCode};
use contract::models::{
    allowed_transition, ApplyRequest, LoginState, TaskCreated, TaskStatus,
};
use contract::{job_key, title_norm};
use contract::constants::*;
use axum::response::IntoResponse;
use serde_json::json;

// ---------------------------------------------------------------------------
// 红线常量（冻结态，逐值断言）
// ---------------------------------------------------------------------------
#[test]
fn redline_constants_frozen() {
    assert_eq!(THROTTLE_SEARCH, 0.5);
    assert_eq!(THROTTLE_APPLY, 0.8);
    assert_eq!(MAX_CONSECUTIVE_FAILS, 4);
    assert_eq!(SENT_PREFIX, "sent");
    assert_eq!(HTTP_PORT, 8765);
    assert_eq!(CDP_PORT, 9222);
    assert_eq!(HOST, "127.0.0.1");
    assert_eq!(BASE, "http://127.0.0.1:8765/api");
    assert_eq!(GREETING_LIMIT, 150);
    assert_eq!(SCHEDULER_INTERVAL_SECS, 5);
    assert_eq!(USED_GREETINGS_KEEP, 500);
    assert_eq!(VERSION, "0.1.0.1");
}

// ---------------------------------------------------------------------------
// 错误体严格 {"detail","code"} + 恰好 7 个错误码
// ---------------------------------------------------------------------------
#[test]
fn error_code_exactly_seven_variants() {
    let all = [
        (ErrorCode::BadRequest, "ERR_BAD_REQUEST", 400u16),
        (ErrorCode::ConfirmRequired, "ERR_CONFIRM_REQUIRED", 400),
        (ErrorCode::NotFound, "ERR_NOT_FOUND", 404),
        (ErrorCode::EngineFailed, "ERR_ENGINE_FAILED", 500),
        (ErrorCode::NotImplemented, "ERR_NOT_IMPLEMENTED", 501),
        (ErrorCode::Validation, "ERR_VALIDATION", 400),
        (ErrorCode::BrowserFailed, "ERR_BROWSER_FAILED", 400),
    ];
    // 恰好七种，无私有码
    assert_eq!(all.len(), 7);

    for (code, expected, status) in all {
        // 序列化即契约字符串
        let ser = serde_json::to_value(code).unwrap();
        assert_eq!(ser, json!(expected));
        assert_eq!(code.as_str(), expected);
        assert_eq!(status_for(code).as_u16(), status);

        // IntoResponse 状态码映射
        let resp = ApiError::new(code, "boom").into_response();
        assert_eq!(resp.status().as_u16(), status);
    }

    // 列出全部错误码序列化结果，确认无遗漏/无重复
    let mut codes: Vec<String> = all.iter().map(|(c, _, _)| c.as_str().to_string()).collect();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), 7);
}

#[test]
fn api_error_body_is_exactly_detail_and_code() {
    let e = ApiError::new(ErrorCode::NotFound, "task not found");
    let v = serde_json::to_value(&e).unwrap();
    let obj = v.as_object().expect("object");
    assert_eq!(obj.len(), 2, "错误体必须严格 2 字段: {v}");
    assert_eq!(obj.get("detail").and_then(|x| x.as_str()), Some("task not found"));
    assert_eq!(obj.get("code").and_then(|x| x.as_str()), Some("ERR_NOT_FOUND"));
    assert!(!obj.contains_key("message"));
    assert!(!obj.contains_key("error"));
}

// ---------------------------------------------------------------------------
// 去重键口径：逐值对齐 src/run_all.py:23-24
//   job_key(company, title) = (strip(company), re.sub(r"\s+", "", title))
// ---------------------------------------------------------------------------
#[test]
fn job_key_matches_python_run_all() {
    // Python run_all.job_key 的等价值（含空白/大小写/全角空格/换行）
    assert_eq!(job_key(" 字节 ", "AI  工程师"), ("字节".to_string(), "AI工程师".to_string()));
    assert_eq!(job_key("腾讯", "后端 开发"), ("腾讯".to_string(), "后端开发".to_string()));
    assert_eq!(job_key("", "x y"), (String::new(), "xy".to_string()));
    assert_eq!(job_key("", ""), (String::new(), String::new()));
    assert_eq!(
        job_key("  Acme  ", "高级 工程师\n实习"),
        ("Acme".to_string(), "高级工程师实习".to_string())
    );
    // 全角空格（U+3000）与制表符、换行在 Python \s+ 下均被去除
    assert_eq!(title_norm("a b\tc\nd\u{3000}e"), "abcde");
    assert_eq!(title_norm("  前后空白  "), "前后空白");
}

// ---------------------------------------------------------------------------
// 任务状态机合法/非法流转
// ---------------------------------------------------------------------------
#[test]
fn state_machine_allowed_and_illegal_transitions() {
    use TaskStatus::*;

    // 合法
    assert!(allowed_transition(Queued, Running));
    assert!(allowed_transition(Queued, Cancelled));
    assert!(allowed_transition(Running, Succeeded));
    assert!(allowed_transition(Running, Failed));
    assert!(allowed_transition(Running, Cancelled));

    // 非法：queued 不能直接到终态
    assert!(!allowed_transition(Queued, Succeeded));
    assert!(!allowed_transition(Queued, Failed));
    assert!(!allowed_transition(Queued, Queued));

    // 非法：running 不能回退/自环
    assert!(!allowed_transition(Running, Queued));
    assert!(!allowed_transition(Running, Running));

    // 非法：终态不可再流转
    for from in [Succeeded, Failed, Cancelled] {
        for to in [Queued, Running, Succeeded, Failed, Cancelled] {
            assert!(
                !allowed_transition(from, to),
                "终态 {from:?} 不应可流转到 {to:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// DTO 默认值（干跑红线：dry 缺省 true、confirm 缺省 false、limit 缺省 12）
// ---------------------------------------------------------------------------
#[test]
fn apply_request_defaults_are_safe() {
    let req: ApplyRequest = serde_json::from_str(r#"{"profile":"p1"}"#).unwrap();
    assert_eq!(req.profile, "p1");
    assert!(req.dry, "dry 缺省必须为 true（干跑红线）");
    assert!(!req.confirm, "confirm 缺省必须为 false");
    assert_eq!(req.limit, 12);
    assert!(req.job_ids.is_none());

    let req2: ApplyRequest = serde_json::from_str(
        r#"{"profile":"p2","dry":false,"confirm":true,"limit":5,"job_ids":[1,2]}"#,
    )
    .unwrap();
    assert!(!req2.dry);
    assert!(req2.confirm);
    assert_eq!(req2.limit, 5);
    assert_eq!(req2.job_ids, Some(vec![1, 2]));
}

#[test]
fn task_created_and_enum_strings() {
    let t = TaskCreated::new("abc123");
    assert_eq!(t.id, "abc123");
    assert_eq!(t.task_id, "abc123");

    let statuses = [
        (TaskStatus::Queued, "queued"),
        (TaskStatus::Running, "running"),
        (TaskStatus::Succeeded, "succeeded"),
        (TaskStatus::Failed, "failed"),
        (TaskStatus::Cancelled, "cancelled"),
    ];
    for (s, expected) in statuses {
        assert_eq!(s.as_str(), expected);
        assert_eq!(serde_json::to_value(s).unwrap(), json!(expected));
    }

    let logins = [
        (LoginState::LoggedIn, "logged_in"),
        (LoginState::NotLoggedIn, "not_logged_in"),
        (LoginState::Unknown, "unknown"),
        (LoginState::NoBossPage, "no_boss_page"),
        (LoginState::NoBrowser, "no_browser"),
    ];
    for (l, expected) in logins {
        assert_eq!(l.as_str(), expected);
        assert_eq!(serde_json::to_value(l).unwrap(), json!(expected));
    }
}
