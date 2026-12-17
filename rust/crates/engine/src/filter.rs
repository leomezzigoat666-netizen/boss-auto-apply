//! 岗位过滤：逐字迁移 src/boss.py 的常量表与 keep()（drop_reason 标注）。
use regex::Regex;
use serde_json::Value as Json;

pub const DEFAULT_CITY: &str = "深圳";

/// 城市码白名单（boss.py CITY_CODES，冻结）。
pub fn city_codes() -> &'static [(&'static str, &'static str)] {
    &[
        ("深圳", "101280600"),
        ("广州", "101280100"),
        ("东莞", "101281600"),
        ("珠海", "101280700"),
        ("惠州", "101280300"),
    ]
}

pub fn code_for_city(city: &str) -> Option<&'static str> {
    city_codes().iter().find(|(c, _)| *c == city).map(|(_, code)| *code)
}

const BAD_COMPANY: &[&str] = &["劳务", "派遣", "人力资源", "中介", "人才服务"];
const BAD_TITLE: &[&str] = &[
    "包吃住", "包住", "包食宿", "可盖章", "工厂", "技培生", "普工", "操作工",
    "流水线", "驻场", "定岗培养", "定向培养", "不限专业", "无责", "数据采集",
    "采集员", "标注", "审核", "编剧", "剪辑", "主播", "直播", "全职",
    "无人机", "音频", "音乐", "语音",
];
const NON_TECH: &[&str] = &[
    "市场", "营销", "策划", "推广", "文案", "新媒体", "媒介", "公关", "销售",
    "客服", "招商", "电销", "运营", "编辑", "招聘", "人事", "行政", "商务拓展",
    "产品", "技术支持", "实施", "运维", "售后", "驻场",
    "设计", "创意", "内容", "创作", "美术", "原画", "视频",
    "教研", "讲师", "教师", "售前", "咨询", "培训", "UI", "UX", "交互", "测试",
];
const OTHER_CITY: &[&str] = &[
    "北京", "上海", "广州", "杭州", "成都", "武汉", "南京", "西安", "苏州",
    "东莞", "珠海", "惠州", "佛山", "长沙", "合肥", "厦门", "重庆", "天津",
    "青岛", "济南", "郑州", "福州", "南昌", "昆明", "贵阳", "大连", "沈阳",
    "哈尔滨", "石家庄", "太原", "宁波", "无锡", "常州", "温州", "嘉兴",
    "中山", "江门", "汕头", "湛江", "南宁", "海口", "兰州", "西宁", "银川",
];

fn junior_re() -> Regex {
    Regex::new(r"(?i)实习|实训|intern|应届|20(2[5-9])届|2[5-9]届|校招|管培|助理|储备|见习").unwrap()
}
fn senior_re() -> Regex {
    Regex::new(r"高级|资深|主管|负责人|专家|总监|经理|架构师|[3-9]年以上|10年以上").unwrap()
}

/// 返回 (是否保留, drop_reason)。逐项对齐 boss.py:keep。
pub fn keep(job: &Json, profile: &Json) -> (bool, &'static str) {
    let title = job.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let company = job.get("company").and_then(|v| v.as_str()).unwrap_or("");
    let area = job.get("area").and_then(|v| v.as_str()).unwrap_or("");
    let tags = job.get("tags").and_then(|v| v.as_array()).cloned().unwrap_or_default();

    let allowed: Vec<String> = profile.get("cities").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_else(|| vec![DEFAULT_CITY.to_string()]);
    let area_clean = area.replace('·', "");
    if !allowed.iter().any(|c| area_clean.starts_with(c)) { return (false, "city"); }
    if senior_re().is_match(title) { return (false, "senior"); }
    if !junior_re().is_match(title) { return (false, "not-junior"); }
    let tags_text = tags.iter().filter_map(|t| t.as_str()).collect::<Vec<_>>().join(" ");
    if (tags_text.contains("硕士") || tags_text.contains("博士")) && !tags_text.contains("本科") {
        return (false, "degree");
    }
    if BAD_COMPANY.iter().any(|w| company.contains(w)) { return (false, "bad-company"); }
    let others = OTHER_CITY.iter().filter(|c| !allowed.iter().any(|a| a == *c));
    if others.into_iter().any(|c| title.contains(c)) { return (false, "other-city"); }
    if BAD_TITLE.iter().any(|w| !w.is_empty() && title.contains(w)) { return (false, "bad-title"); }
    if NON_TECH.iter().any(|w| title.contains(w)) { return (false, "non-tech"); }
    let exclude: Vec<String> = profile.get("exclude").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
    let include: Vec<String> = profile.get("include").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
    let tl = title.to_lowercase();
    if exclude.iter().any(|w| tl.contains(w)) { return (false, "off-family"); }
    if !include.iter().any(|w| tl.contains(w)) { return (false, "not-family"); }
    (true, "ok")
}
