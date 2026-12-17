//! JD 调研统计：analyze 纯函数，逐字对齐 survey_jd.py:208-213 与 survey_service.analyze。
//! rate = round(c/n, 3)，排序 key = (-count, skill)。
use serde_json::{json, Value as Json};

/// 技能词典 canonical -> 别名（survey_jd.SKILL_DICT，AI 应用族，冻结）。
pub fn skill_dict(family: &str) -> Vec<(String, Vec<String>)> {
    if family == "embedded" { return skill_dict_embedded(); }
    let pairs: &[(&str, &[&str])] = &[
        ("Python", &["python"]),
        ("Java", &["java"]),
        ("Go", &["golang", "go语言"]),
        ("TypeScript/JS", &["typescript", "javascript", " js ", "node.js", "nodejs"]),
        ("SQL", &["sql"]),
        ("C++", &["c++"]),
        ("FastAPI", &["fastapi"]),
        ("Flask", &["flask"]),
        ("Django", &["django"]),
        ("Spring", &["spring"]),
        ("React", &["react"]),
        ("Vue", &["vue"]),
        ("LLM/大模型", &["大模型", "llm", "gpt", "通义", "文心", "qwen", "deepseek"]),
        ("RAG", &["rag", "检索增强"]),
        ("Agent", &["agent", "智能体", "工作流编排"]),
        ("LangChain", &["langchain"]),
        ("LlamaIndex", &["llamaindex"]),
        ("Prompt 工程", &["prompt", "提示词"]),
        ("Function Calling", &["function call", "工具调用", "function_calling"]),
        ("MCP", &["mcp"]),
        ("微调", &["微调", "fine-tun", "sft", "lora"]),
        ("向量检索", &["向量", "embedding", "faiss", "milvus", "pgvector", "chroma", "qdrant"]),
        ("多模态", &["多模态", "multimodal"]),
        ("OCR/文档解析", &["ocr", "文档解析", "pdf解析", "版面"]),
        ("评测", &["评测", "评估体系", "benchmark"]),
        ("MySQL", &["mysql"]),
        ("Redis", &["redis"]),
        ("PostgreSQL", &["postgres", "pgsql"]),
        ("MongoDB", &["mongodb", "mongo"]),
        ("Elasticsearch", &["elasticsearch", " es "]),
        ("Kafka", &["kafka"]),
        ("Celery", &["celery"]),
        ("Docker", &["docker", "容器化"]),
        ("Kubernetes", &["kubernetes", "k8s"]),
        ("Linux", &["linux"]),
        ("Git", &["git"]),
        ("Nginx", &["nginx"]),
        ("WebSocket/SSE", &["websocket", "sse", "流式输出"]),
        ("gRPC", &["grpc"]),
        ("高并发/异步", &["高并发", "并发", "异步", "async"]),
        ("性能优化", &["性能优化", "性能调优", "压测", "qps"]),
        ("分布式", &["分布式", "微服务"]),
        ("单元测试", &["单元测试", "pytest", "junit", "自动化测试"]),
        ("CI/CD", &["ci/cd", "持续集成", "jenkins", "github actions"]),
    ];
    pairs.iter().map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect())).collect()
}

fn skill_dict_embedded() -> Vec<(String, Vec<String>)> {
    let pairs: &[(&str, &[&str])] = &[
        ("C 语言", &["c语言", "c 语言"]), ("C++", &["c++"]), ("Python", &["python"]),
        ("汇编", &["汇编", "assembly"]),
        ("单片机/MCU", &["单片机", "mcu", "stm32", "esp32", "gd32", "nrf", "瑞萨", "nxp"]),
        ("RTOS", &["rtos", "freertos", "ucos", "rt-thread", "zephyr"]),
        ("Linux 内核/驱动", &["驱动开发", "内核", "设备树", "kernel", "字符设备"]),
        ("BSP/固件", &["bsp", "固件", "bootloader", "uboot", "刷机"]),
        ("通信总线", &["i2c", "spi", "uart", "can", "modbus", "rs485", "串口"]),
        ("无线协议", &["蓝牙", "ble", "wifi", "zigbee", "lora", "nb-iot", "4g", "5g"]),
        ("交叉编译/构建", &["交叉编译", "makefile", "cmake", "gcc", "keil", "iar"]),
        ("调试手段", &["示波器", "逻辑分析仪", "jtag", "gdb", "抓包", "万用表"]),
        ("PCB/原理图", &["pcb", "原理图", "电路设计", "layout"]),
        ("Linux 应用", &["linux", "shell", "ubuntu"]),
        ("Qt/上位机", &["qt", "上位机", "界面开发"]),
        ("Python 工具链", &["python"]),
        ("Git", &["git", "svn"]),
        ("算法/图像", &["图像", "视觉", "opencv", "信号处理", "pid", "滤波"]),
        ("AI 模型", &["大模型", "人工智能", "机器学习", "深度学习"]),
        ("测试/验证", &["单元测试", "hil", "台架", "自动化测试"]),
        ("量产/工艺", &["量产", "工艺", "emc", "认证"]),
    ];
    pairs.iter().map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect())).collect()
}

/// hit：`" " + text.lower() + " "` 后子串匹配（对齐 survey_jd.hit）。
pub fn hit(text: &str, aliases: &[String]) -> bool {
    let t = format!(" {} ", text.to_lowercase());
    aliases.iter().any(|a| t.contains(&a.to_lowercase()))
}

/// 统计条目。
#[derive(Debug, Clone)]
pub struct SurveyStat {
    pub skill: String,
    pub count: i64,
    pub rate: f64,
}

/// analyze：给定样本(jd 文本)与词典，返回统计；rate=round(c/n,3)，按 (-count, skill) 排序。
pub fn analyze(samples: &[Json], dict: &[(String, Vec<String>)]) -> Vec<SurveyStat> {
    let n = samples.len();
    if n == 0 { return vec![]; }
    let mut stats = Vec::new();
    for (skill, aliases) in dict {
        let c = samples.iter().filter(|s| {
            let jd = s.get("jd").and_then(|v| v.as_str()).unwrap_or("");
            hit(jd, aliases)
        }).count() as i64;
        if c > 0 {
            let rate = ((c as f64 / n as f64) * 1000.0).round() / 1000.0; // round(c/n, 3)
            stats.push(SurveyStat { skill: skill.clone(), count: c, rate });
        }
    }
    stats.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.skill.cmp(&b.skill)));
    stats
}

pub fn stats_to_json(stats: &[SurveyStat]) -> Json {
    Json::Array(stats.iter().map(|s| json!({"skill": s.skill, "count": s.count, "rate": s.rate})).collect())
}
