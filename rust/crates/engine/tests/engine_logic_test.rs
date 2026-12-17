//! engine crate 纯逻辑测试（TASK-04）。
//!
//! 覆盖 tech-design §六 纯逻辑层：话术生成（≤150 / 历史去重 / focus 空回退 CR-008）、
//! survey analyze（rate=round(c/n,3) 与 (-count,skill) 排序）、岗位过滤 keep（含 CR-006
//! 兰州/西宁/银川）、简历 HTML 模板、sent 判据、连续失败中止判据、drain_plan、parse_jd。
//! 全部无网络/无 CDP/无数据库。

use engine::boss::{drain_plan, is_sent, should_abort, Job};
use engine::filter::{code_for_city, keep};
use engine::greeting::{make_greeting, parse_jd, skill_do};
use engine::resume_html::render_resume_html;
use engine::survey::{analyze, hit, stats_to_json};
use serde_json::{json, Value as Json};
use std::collections::HashSet;

// ---------------------------------------------------------------------------
// 话术生成：≤150、历史去重、focus 空回退
// ---------------------------------------------------------------------------
fn phrases_profile(focus: Json) -> Json {
    json!({
        "phrases": {
            "python": "能用 Python 编写接口服务与批处理脚本",
            "sql": "能用 SQL 造数据、查日志",
            "redis": "了解 Redis 任务队列与缓存"
        },
        "greeting_focus": focus
    })
}

#[test]
fn greeting_has_limit_and_dedups_history() {
    let profile = phrases_profile(json!(["python", "sql", "redis"]));
    let jd = "招聘 Python 后端，熟悉 SQL 与 Redis";
    let g1 = make_greeting(jd, &profile, 150, &[]);
    assert!(!g1.is_empty());
    assert!(g1.chars().count() <= 150, "话术长度必须 ≤150 字符");
    assert!(
        g1.contains("Python") || g1.contains("SQL") || g1.contains("Redis"),
        "应命中 JD 技能短句: {g1}"
    );

    // 历史去重：把 g1 放进 used，下一次必须换一条未用过的候选
    let g2 = make_greeting(jd, &profile, 150, &[g1.clone()]);
    assert_ne!(g1, g2, "used_greetings 去重未生效，重复命中同一话术");
    assert!(g2.chars().count() <= 150);
}

#[test]
fn greeting_focus_empty_array_falls_back_to_full_table() {
    // CR-008：greeting_focus 为空数组（非缺省）时应回退全表；JD 无技术命中也要能取出短句
    let profile = phrases_profile(json!([]));
    let jd = "负责日常事务性工作，协助团队完成各项任务";
    let g = make_greeting(jd, &profile, 150, &[]);
    assert!(
        g.contains("能用 Python") || g.contains("能用 SQL") || g.contains("了解 Redis"),
        "focus 空数组未回退全表，导致泛化兜底话术: {g}"
    );
    assert!(g.chars().count() <= 150);
}

#[test]
fn greeting_truncates_to_limit_with_long_phrases() {
    // 三条互不相同但各自 >150 字符的长短句 → 模板候选全部超限 → 走兜底并按字符截断到 150
    let p1 = "技能一".repeat(60);
    let p2 = "技能二".repeat(60);
    let p3 = "技能三".repeat(60);
    let profile = json!({
        "phrases": { "python": p1, "sql": p2, "redis": p3 },
        "greeting_focus": ["python", "sql", "redis"]
    });
    let g = make_greeting("python sql redis", &profile, 150, &[]);
    assert_eq!(g.chars().count(), 150, "超长话术应按字符截断到 150");
}

#[test]
fn parse_jd_hits_known_skills() {
    let table: Vec<(String, String)> = skill_do()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let hits = parse_jd("熟悉 Python 和 SQL，了解 Redis 队列", &table);
    assert!(hits.contains(&"python".to_string()), "hits={hits:?}");
    assert!(hits.contains(&"sql".to_string()), "hits={hits:?}");
    assert!(hits.contains(&"redis".to_string()), "hits={hits:?}");
}

// ---------------------------------------------------------------------------
// survey analyze：rate=round(c/n,3) 与 (-count, skill) 排序
// ---------------------------------------------------------------------------
#[test]
fn survey_analyze_rate_and_sorting() {
    let dict = vec![
        ("One".to_string(), vec!["one".to_string()]),
        ("Two".to_string(), vec!["two".to_string()]),
        ("Three".to_string(), vec!["three".to_string()]),
    ];
    // n=3：one 命中 2 次，two 命中 2 次，three 命中 1 次
    let samples = vec![
        json!({"jd": "one three"}),
        json!({"jd": "one two"}),
        json!({"jd": "two"}),
    ];
    let stats = analyze(&samples, &dict);
    assert_eq!(stats.len(), 3);

    // 排序 key = (-count, skill)：同 count 时按 skill 字典序（One < Two）
    assert_eq!(stats[0].skill, "One");
    assert_eq!(stats[0].count, 2);
    assert!((stats[0].rate - 0.667).abs() < 1e-9, "rate={}", stats[0].rate);

    assert_eq!(stats[1].skill, "Two");
    assert_eq!(stats[1].count, 2);
    assert!((stats[1].rate - 0.667).abs() < 1e-9, "rate={}", stats[1].rate);

    assert_eq!(stats[2].skill, "Three");
    assert_eq!(stats[2].count, 1);
    assert!((stats[2].rate - 0.333).abs() < 1e-9, "rate={}", stats[2].rate);

    // stats_to_json 结构
    let arr = stats_to_json(&stats);
    let a = arr.as_array().unwrap();
    assert_eq!(a.len(), 3);
    assert_eq!(a[0].get("skill").and_then(|v| v.as_str()), Some("One"));
    assert_eq!(a[0].get("count").and_then(|v| v.as_i64()), Some(2));
}

#[test]
fn survey_analyze_empty_samples() {
    let dict = vec![("One".to_string(), vec!["one".to_string()])];
    assert!(analyze(&[], &dict).is_empty());
}

#[test]
fn survey_hit_is_case_insensitive_and_padded() {
    assert!(hit("熟悉Java后端", &["java".to_string()]));
    assert!(!hit("nothing here", &["java".to_string()]));
    // hit 用 " " + text + " " 包裹，可匹配带边界的别名
    assert!(hit("使用 node.js 框架", &["node.js".to_string()]));
}

// ---------------------------------------------------------------------------
// 岗位过滤 keep：含 CR-006 三城（兰州/西宁/银川）
// ---------------------------------------------------------------------------
fn base_profile() -> Json {
    json!({
        "cities": ["深圳"],
        "include": ["python"],
        "exclude": []
    })
}

fn job(title: &str, company: &str, area: &str, tags: &[&str]) -> Json {
    json!({
        "title": title,
        "company": company,
        "area": area,
        "tags": tags
    })
}

#[test]
fn filter_keep_accepts_matching_junior_job() {
    let (ok, why) = keep(
        &job("Python 开发实习生", "某某科技有限公司", "深圳·南山", &["本科"]),
        &base_profile(),
    );
    assert!(ok, "应保留，实际丢弃原因: {why}");
    assert_eq!(why, "ok");
}

#[test]
fn filter_other_city_includes_lanzhou_xining_yinchuan() {
    // CR-006：兰州/西宁/银川 必须被标 other-city（标题含实习以通过 junior 前置）
    for city in ["兰州", "西宁", "银川"] {
        let title = format!("{city} Python 实习生");
        let (ok, why) = keep(
            &job(&title, "某某科技", "深圳·南山", &["本科"]),
            &base_profile(),
        );
        assert!(!ok, "{city} 应被丢弃");
        assert_eq!(why, "other-city", "{city} 的 drop_reason 应为 other-city");
    }
}

#[test]
fn filter_keep_reason_matrix() {
    let profile = base_profile();

    // 城市不在白名单
    let (ok, why) = keep(&job("Python 实习生", "某某科技", "北京·海淀", &["本科"]), &profile);
    assert!(!ok);
    assert_eq!(why, "city");

    // 高级/资深
    let (ok, why) = keep(&job("高级 Python 实习生", "某某科技", "深圳·南山", &["本科"]), &profile);
    assert!(!ok);
    assert_eq!(why, "senior");

    // 非实习/应届
    let (ok, why) = keep(&job("Python 开发工程师", "某某科技", "深圳·南山", &["本科"]), &profile);
    assert!(!ok);
    assert_eq!(why, "not-junior");

    // 学历（硕士且无本科）
    let (ok, why) = keep(&job("Python 实习生", "某某科技", "深圳·南山", &["硕士"]), &profile);
    assert!(!ok);
    assert_eq!(why, "degree");

    // 派遣/人力公司
    let (ok, why) = keep(&job("Python 实习生", "某某人力资源有限公司", "深圳·南山", &["本科"]), &profile);
    assert!(!ok);
    assert_eq!(why, "bad-company");

    // 非技术标题
    let (ok, why) = keep(&job("销售实习生", "某某科技", "深圳·南山", &["本科"]), &profile);
    assert!(!ok);
    assert_eq!(why, "non-tech");

    // exclude 命中
    let exclude_profile = json!({"cities":["深圳"],"include":["python"],"exclude":["python"]});
    let (ok, why) = keep(&job("Python 实习生", "某某科技", "深圳·南山", &["本科"]), &exclude_profile);
    assert!(!ok);
    assert_eq!(why, "off-family");

    // include 未命中
    let include_profile = json!({"cities":["深圳"],"include":["java"],"exclude":[]});
    let (ok, why) = keep(&job("Python 实习生", "某某科技", "深圳·南山", &["本科"]), &include_profile);
    assert!(!ok);
    assert_eq!(why, "not-family");
}

#[test]
fn filter_city_codes() {
    assert_eq!(code_for_city("深圳"), Some("101280600"));
    assert_eq!(code_for_city("广州"), Some("101280100"));
    assert_eq!(code_for_city("不存在城市"), None);
}

// ---------------------------------------------------------------------------
// 简历 HTML 模板
// ---------------------------------------------------------------------------
#[test]
fn resume_html_renders_all_sections_and_direction() {
    let profile = json!({
        "label": "方向X",
        "name": "张三",
        "headline": "求职意向",
        "contact": "联系 {direction}",
        "skills": "· 技能一\n· 技能二",
        "projects": [{
            "name": "项目甲",
            "role": "负责人",
            "start": "2024",
            "end": "",
            "achievement": "达成了一个结果",
            "desc": "项目描述",
            "link": "https://example.com"
        }],
        "edu": [{
            "school": "某大学",
            "period": "2020-2024",
            "major": "计算机",
            "degree": "本科",
            "extra": "GPA 3.8",
            "certs": "英语六级"
        }],
        "typography": {"font_pt": "10pt", "line_height": "1.5"}
    });
    let html = render_resume_html(&profile);
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("张三"));
    assert!(html.contains("联系 方向X"), "direction 空时回退 label，并替换占位符");
    assert!(!html.contains("{direction}"));
    assert!(html.contains("技能一"));
    assert!(html.contains("项目甲"));
    assert!(html.contains("至今"), "end 为空应显示 至今");
    assert!(html.contains("某大学"));
    assert!(html.contains("font-size:10pt; line-height:1.5;"));
}

#[test]
fn resume_html_default_typography() {
    let profile = json!({"name": "李四"});
    let html = render_resume_html(&profile);
    assert!(html.contains("font-size:10.1pt; line-height:1.60;"));
    assert!(html.contains("李四"));
}

// ---------------------------------------------------------------------------
// sent 判据 / 连续失败中止 / drain_plan / Job JSON
// ---------------------------------------------------------------------------
#[test]
fn is_sent_matches_prefix_contract() {
    assert!(is_sent("sent"));
    assert!(is_sent("sent-ok|您好"));
    assert!(!is_sent("dry:您好"));
    assert!(!is_sent("unverified:last"));
    assert!(!is_sent("closed"));
    assert!(!is_sent(""));
    assert!(!is_sent("SENT-upper"));
}

#[test]
fn should_abort_at_four_consecutive_fails() {
    assert!(!should_abort(0, 3));
    assert!(should_abort(0, 4));
    assert!(should_abort(5, 4));
}

#[test]
fn drain_plan_filters_done_keys_and_limits() {
    let items = vec![
        json!({"company": "A", "title": "t1"}),
        json!({"company": "B", "title": "t2"}),
        json!({"company": "C", "title": "t3"}),
    ];
    let mut done: HashSet<(String, String)> = HashSet::new();
    done.insert(("A".to_string(), "t1".to_string()));

    let plan = drain_plan(&items, 10, &done);
    assert_eq!(plan.len(), 2, "已送达的 A/t1 应被过滤");

    let plan_limited = drain_plan(&items, 1, &done);
    assert_eq!(plan_limited.len(), 1, "应受 limit 截断");
}

#[test]
fn job_from_json_roundtrip_fields() {
    let j = Job::from_json(&json!({
        "title": "岗位", "href": "/h", "url": "https://x", "company": "C",
        "area": "深圳", "tags": ["a", "b"]
    }));
    assert_eq!(j.title, "岗位");
    assert_eq!(j.company, "C");
    assert_eq!(j.area, "深圳");
    assert_eq!(j.tags, vec!["a".to_string(), "b".to_string()]);
    let out = j.to_json();
    assert_eq!(out.get("title").and_then(|v| v.as_str()), Some("岗位"));
}

#[test]
fn collect_outcome_json() {
    assert_eq!(engine::collect_outcome(3), json!({"added": 3}));
}
