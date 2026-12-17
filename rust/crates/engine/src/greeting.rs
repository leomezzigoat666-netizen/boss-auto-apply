//! 话术生成：逐字迁移 src/pipeline.py（SKILL_DO/ABILITY_MAP/模板/去重）。
//! 上限 150 字符、命中技术词取 2~3 条互不重复短句、模板轮换 + 历史去重。
use serde_json::Value as Json;

/// 技术词 → 实操短句（pipeline.SKILL_DO，冻结默认表）。
pub fn skill_do() -> &'static [(&'static str, &'static str)] {
    &[
        ("rag", "了解 RAG 检索、重排与上下文压缩链路"),
        ("rerank", "了解重排与相似度打分"),
        ("embedding", "了解 Embedding 召回与阈值调优"),
        ("compress", "了解上下文压缩与 Token 预算"),
        ("eval", "了解评测集构建与指标对比"),
        ("prompt", "了解 Prompt 设计与兜底校验"),
        ("agent", "了解 Agent 多步任务编排"),
        ("python", "能用 Python 编写接口服务与批处理脚本"),
        ("data", "了解数据清洗、校验与入库流程"),
        ("mysql", "了解 MySQL 联表查询与索引"),
        ("sql", "能用 SQL 造数据、查日志"),
        ("redis", "了解 Redis 任务队列与缓存"),
        ("fastapi", "能用 FastAPI 搭建接口层"),
        ("docker", "了解 Docker 镜像构建与部署"),
        ("pytest", "能写 Pytest 接口与边界用例"),
        ("llm", "了解大模型 API 接入与适配"),
        ("langchain", "了解 LangChain 多步流程编排"),
    ]
}

/// JD 中文能力要求 → 技术词（pipeline.ABILITY_MAP）。
fn ability_map() -> &'static [(&'static str, &'static str)] {
    &[
        ("检索", "rag"), ("召回", "rag"), ("重排", "rerank"), ("向量", "embedding"),
        ("评测", "eval"), ("评估", "eval"), ("指标", "eval"), ("效果", "eval"),
        ("提示词", "prompt"), ("prompt", "prompt"), ("对齐", "prompt"),
        ("agent", "agent"), ("智能体", "agent"), ("编排", "agent"),
        ("python", "python"), ("脚本", "python"),
        ("数据清洗", "data"), ("数据处理", "data"), ("语料", "data"), ("标注", "data"),
        ("数据库", "mysql"), ("sql", "sql"),
        ("缓存", "redis"), ("队列", "redis"),
        ("接口", "fastapi"), ("服务", "fastapi"), ("后端", "fastapi"),
        ("部署", "docker"), ("容器", "docker"),
        ("测试", "pytest"),
        ("大模型", "llm"), ("llm", "llm"),
        ("langchain", "langchain"),
        ("嵌入式", "mcu"), ("单片机", "mcu"), ("stm32", "mcu"), ("nrf52", "mcu"), ("mcu", "mcu"),
        ("rtos", "rtos"), ("freertos", "rtos"), ("实时操作系统", "rtos"),
        ("i2c", "bus"), ("spi", "bus"), ("uart", "bus"), ("can", "bus"), ("串口", "bus"), ("总线", "bus"),
        ("驱动", "linux"), ("内核", "linux"), ("bsp", "linux"), ("嵌入式linux", "linux"),
        ("示波器", "debug"), ("逻辑分析仪", "debug"), ("jtag", "debug"), ("swd", "debug"),
        ("原理图", "pcb"), ("pcb", "pcb"), ("电路", "pcb"),
        ("传感器", "sensor"), ("makefile", "tool"), ("cmake", "tool"), ("交叉编译", "tool"),
        ("图像", "img"), ("opencv", "img"), ("视觉", "img"),
    ]
}

const TEMPLATES3: [&str; 2] = [
    "您好。{a}，{b}，{c}。方便看看我的简历吗？",
    "您好，{a}，{b}，{c}。简历上还有细节，方便的话可以看看。",
];
const TEMPLATES2: [&str; 4] = [
    "您好。{a}，{b}。方便看看我的简历吗？",
    "您好，{a}；{b}。简历方便您看下吗？",
    "您好。{a}，{b}。想请您看看是否匹配。",
    "您好。{a}；{b}。如果方向合适，想跟您聊聊具体做什么。",
];

/// 解析 JD 命中技术词集合。
pub fn parse_jd(text: &str, table: &[(String, String)]) -> Vec<String> {
    let t = text.to_lowercase();
    let mut hits: Vec<String> = Vec::new();
    for (k, _) in table {
        if t.contains(k) && !hits.contains(k) { hits.push(k.clone()); }
    }
    for (cn, k) in ability_map() {
        if t.contains(*cn) && !hits.iter().any(|h| h == *k) { hits.push((*k).to_string()); }
    }
    hits
}

fn template_table(profile: &Json) -> Vec<(String, String)> {
    if let Some(phrases) = profile.get("phrases").and_then(|v| v.as_object()) {
        let mut out = Vec::new();
        for (k, v) in phrases {
            if let Some(s) = v.as_str() { out.push((k.clone(), s.to_string())); }
        }
        if !out.is_empty() { return out; }
    }
    skill_do().iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// 生成话术（对齐 pipeline.make_greeting）。used 为历史话术集合，生成后由调用方写回。
pub fn make_greeting(jd_text: &str, profile: &Json, limit: usize, used: &[String]) -> String {
    let table = template_table(profile);
    let lookup = |k: &str| table.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.clone());
    // CR-008：空数组回退全表（对齐基线 `profile.get("greeting_focus") or list(table)`）。
    let focus_raw: Vec<String> = profile.get("greeting_focus").and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let focus: Vec<String> = if focus_raw.is_empty() {
        table.iter().map(|(k, _)| k.clone()).collect()
    } else {
        focus_raw
    };
    let hits = parse_jd(jd_text, &table);
    let mut ordered: Vec<String> = focus.iter().filter(|k| hits.contains(k)).cloned().collect();
    let mut extra: Vec<String> = hits.iter().filter(|k| !ordered.contains(k)).cloned().collect();
    ordered.append(&mut extra);

    let mut picked: Vec<String> = Vec::new();
    let phrase_of = |k: &str| lookup(k).unwrap_or_default();
    for k in &ordered {
        if picked.len() >= 3 { break; }
        let p = phrase_of(k);
        if !p.is_empty() && !picked.contains(&p) { picked.push(p); }
    }
    if picked.len() < 3 {
        let mut rest: Vec<String> = focus.iter()
            .filter(|k| lookup(k).is_some() && !ordered.contains(k))
            .filter(|k| !picked.contains(&phrase_of(k)))
            .cloned().collect();
        // 稳定轮换代替 random.shuffle，保证确定性；选取分散项。
        for (i, k) in rest.drain(..).enumerate() {
            if picked.len() >= 3 { break; }
            if i % 2 == 0 || picked.len() < 2 { picked.push(phrase_of(&k)); }
        }
    }

    let mut candidates: Vec<String> = Vec::new();
    if picked.len() >= 3 {
        for tpl in TEMPLATES3 {
            for rot in 0..3 {
                let q = [&picked[rot], &picked[(rot+1)%3], &picked[(rot+2)%3]];
                let txt = tpl.replace("{a}", q[0]).replace("{b}", q[1]).replace("{c}", q[2]);
                if txt.chars().count() <= limit { candidates.push(txt); }
            }
        }
    }
    if picked.len() >= 2 {
        for tpl in TEMPLATES2 {
            for rot in 0..2 {
                let q = [&picked[rot], &picked[(rot+1)%2]];
                let txt = tpl.replace("{a}", q[0]).replace("{b}", q[1]);
                if txt.chars().count() <= limit { candidates.push(txt); }
            }
        }
    }
    if candidates.is_empty() {
        candidates.push(format!("您好。{}。方便看看我的简历吗？", picked.get(0).cloned().unwrap_or_default()));
    }
    let used_set: std::collections::HashSet<&str> = used.iter().map(String::as_str).collect();
    let fresh: Vec<&String> = candidates.iter().filter(|c| !used_set.contains(c.as_str())).collect();
    let pick = if let Some(f) = fresh.first() { (*f).clone() } else { candidates[0].clone() };
    pick.chars().take(limit).collect()
}
