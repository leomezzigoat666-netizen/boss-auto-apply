"""岗位族技能调研：抓真实 JD 正文，统计技能词命中率（分母 = 采到的 JD 条数）。

用法：
  python survey_jd.py --family ai_app            # 调研 AI 应用开发族
  python survey_jd.py --keywords a,b,c --limit 25
输出：reports/survey_<family>.json
"""
import argparse
import json
import os
import re
import sys
import time

sys.path.insert(0, ".")
from cdp import B, ROOT
import boss

# 技能词典：canonical -> 命中用到的别名（大小写不敏感）
SKILL_DICT = {
    "Python": ["python"],
    "Java": ["java"],
    "Go": ["golang", "go语言"],
    "TypeScript/JS": ["typescript", "javascript", " js ", "node.js", "nodejs"],
    "SQL": ["sql"],
    "C++": ["c++"],

    "FastAPI": ["fastapi"],
    "Flask": ["flask"],
    "Django": ["django"],
    "Spring": ["spring"],
    "React": ["react"],
    "Vue": ["vue"],

    "LLM/大模型": ["大模型", "llm", "gpt", "通义", "文心", "qwen", "deepseek"],
    "RAG": ["rag", "检索增强"],
    "Agent": ["agent", "智能体", "工作流编排"],
    "LangChain": ["langchain"],
    "LlamaIndex": ["llamaindex"],
    "Prompt 工程": ["prompt", "提示词"],
    "Function Calling": ["function call", "工具调用", "function_calling"],
    "MCP": ["mcp"],
    "微调": ["微调", "fine-tun", "sft", "lora"],
    "向量检索": ["向量", "embedding", "faiss", "milvus", "pgvector", "chroma", "qdrant"],
    "多模态": ["多模态", "multimodal"],
    "OCR/文档解析": ["ocr", "文档解析", "pdf解析", "版面"],
    "评测": ["评测", "评估体系", "benchmark"],

    "MySQL": ["mysql"],
    "Redis": ["redis"],
    "PostgreSQL": ["postgres", "pgsql"],
    "MongoDB": ["mongodb", "mongo"],
    "Elasticsearch": ["elasticsearch", " es "],
    "Kafka": ["kafka"],
    "Celery": ["celery"],

    "Docker": ["docker", "容器化"],
    "Kubernetes": ["kubernetes", "k8s"],
    "Linux": ["linux"],
    "Git": ["git"],
    "Nginx": ["nginx"],
    "WebSocket/SSE": ["websocket", "sse", "流式输出"],
    "gRPC": ["grpc"],

    "高并发/异步": ["高并发", "并发", "异步", "async"],
    "性能优化": ["性能优化", "性能调优", "压测", "qps"],
    "分布式": ["分布式", "微服务"],
    "单元测试": ["单元测试", "pytest", "junit", "自动化测试"],
    "CI/CD": ["ci/cd", "持续集成", "jenkins", "github actions"],
}

FAMILIES = {
    "ai_app": {
        "label": "AI 应用开发 / LLM 应用工程",
        "keywords": [
            "AI应用开发实习", "大模型应用开发实习", "LLM应用开发实习", "AI应用工程师实习",
            "大模型开发实习", "RAG实习", "AI Agent开发实习", "AI后端实习",
            "大模型工程实习", "Python AI实习", "AI平台开发实习", "智能体开发实习",
        ],
    },
    "backend": {
        "label": "后端开发",
        "keywords": ["Python后端实习", "后端开发实习", "服务端开发实习", "Java后端实习",
                     "后端实习生 深圳", "API开发实习"],
    },
    "algo": {
        "label": "算法（大模型应用方向）",
        "keywords": ["大模型算法实习", "算法实习生", "NLP实习", "机器学习实习"],
    },
    "embedded": {
        "label": "嵌入式软件 / 驱动 / 固件",
        "keywords": ["嵌入式软件实习", "嵌入式开发实习", "嵌入式实习生", "单片机实习",
                     "STM32实习", "驱动开发实习", "固件开发实习", "嵌入式Linux实习",
                     "C语言实习", "BSP实习", "MCU实习", "嵌入式软件工程师实习"],
    },
}

# 嵌入式族的技能词典：和 AI 应用族完全不是一套
SKILL_DICT_EMBEDDED = {
    "C 语言": ["c语言", "c 语言"],
    "C++": ["c++"],
    "Python": ["python"],
    "汇编": ["汇编", "assembly"],
    "单片机/MCU": ["单片机", "mcu", "stm32", "esp32", "gd32", "nrf", "瑞萨", "nxp"],
    "RTOS": ["rtos", "freertos", "ucos", "rt-thread", "zephyr"],
    "Linux 内核/驱动": ["驱动开发", "内核", "设备树", "kernel", "字符设备"],
    "BSP/固件": ["bsp", "固件", "bootloader", "uboot", "刷机"],
    "通信总线": ["i2c", "spi", "uart", "can", "modbus", "rs485", "串口"],
    "无线协议": ["蓝牙", "ble", "wifi", "zigbee", "lora", "nb-iot", "4g", "5g"],
    "交叉编译/构建": ["交叉编译", "makefile", "cmake", "gcc", "keil", "iar"],
    "调试手段": ["示波器", "逻辑分析仪", "jtag", "gdb", "抓包", "万用表"],
    "PCB/原理图": ["pcb", "原理图", "电路设计", "layout"],
    "Linux 应用": ["linux", "shell", "ubuntu"],
    "Qt/上位机": ["qt", "上位机", "界面开发"],
    "Python 工具链": ["python"],
    "Git": ["git", "svn"],
    "算法/图像": ["图像", "视觉", "opencv", "信号处理", "pid", "滤波"],
    "AI 模型": ["大模型", "人工智能", "机器学习", "深度学习"],
    "测试/验证": ["单元测试", "hil", "台架", "自动化测试"],
    "量产/工艺": ["量产", "工艺", "emc", "认证"],
}

EXCLUDE_TITLE_EMBEDDED = ("产品", "运营", "销售", "技术支持", "实施", "咨询", "教研", "讲师",
                          "客服", "市场", "行政", "人力", "招聘", "设计", "创意", "内容",
                          "编辑", "交付", "售后", "商务", "测试", "质量", "算法", "大模型",
                          "AI应用", "前端", "后端", "Java", "Web",
                          # 搜索会混进来的泛实习岗/硬件岗
                          "业务", "助手", "装配", "工艺", "自动化", "机器人", "供住宿",
                          "包住", "三方", "硬件开发", "Ai硬件", "投资", "控股",
                          "java", "机械", "硬件实习生", "Skill", "LLM", "web", "UE", "应用开发")

# 调研口径：只留技术岗。产品/运营/技术支持这些岗位的 JD 讲的是另一套能力，
# 混进来会让"技能命中率"失真（分母被污染）。
EXCLUDE_TITLE = ("产品", "运营", "销售", "技术支持", "实施", "咨询", "教研", "讲师",
                 "客服", "市场", "行政", "人力", "招聘", "设计", "创意", "内容", "编辑",
                 "测试", "交付", "售后", "商务", "硬件", "嵌入式", "结构", "电子",
                 "电气", "机械", "光学", "机器人")


def hit(text, aliases):
    t = " " + text.lower() + " "
    return any(a.lower() in t for a in aliases)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--family", default="ai_app")
    ap.add_argument("--keywords", default="")
    ap.add_argument("--limit", type=int, default=25)
    ap.add_argument("--cities", default="")
    ap.add_argument("--pages", type=int, default=1)
    args = ap.parse_args()

    fam = FAMILIES.get(args.family, FAMILIES["ai_app"])
    kws = [k.strip() for k in args.keywords.split(",") if k.strip()] or fam["keywords"]
    # 族相关的口径：词表、排除项、城市
    sdict = SKILL_DICT_EMBEDDED if args.family == "embedded" else SKILL_DICT
    excl = EXCLUDE_TITLE_EMBEDDED if args.family == "embedded" else EXCLUDE_TITLE
    cities = tuple(args.cities.split(",")) if args.cities else ("深圳", "广州")
    profile = {"include": [], "exclude": []}  # 调研阶段不做方向过滤，只按城市/实习筛

    b = B()
    seen, jobs = set(), []
    for city in cities:
        code = boss.CITY_CODES.get(city, boss.CITY_CODE)
        for kw in kws:
            for page in range(1, args.pages + 1):
                cards = boss.search(b, kw, code, page)
                for j in cards:
                    if not any(j.area.replace("·", "").startswith(c) for c in cities):
                        continue
                    if not re.search(r"实习|实训|intern", j.title, re.I):
                        continue
                    if any(w in j.title for w in excl):
                        continue
                    if j.url in seen:
                        continue
                    seen.add(j.url)
                    jobs.append(j)
                print(f"[搜索] {city} {kw} p{page}: 累计候选 {len(jobs)}")
                if len(jobs) >= args.limit * 2:
                    break
            if len(jobs) >= args.limit * 2:
                break
        if len(jobs) >= args.limit * 2:
            break

    samples = []
    for j in jobs:
        if len(samples) >= args.limit:
            break
        try:
            boss.open_job(b, j)
        except Exception as e:
            print("  [skip]", j.title[:20], e)
            continue
        if not getattr(j, "jd", "") or len(j.jd) < 40:
            continue
        samples.append({"title": j.title, "company": j.company, "url": j.url,
                        "area": j.area, "jd": j.jd})
        print(f"  [JD {len(samples)}] {j.title[:26]} | {j.company[:14]} | {len(j.jd)} 字")

    n = len(samples)
    if not n:
        print("没有采到 JD")
        return

    stats = []
    for skill, aliases in sdict.items():
        c = sum(1 for s in samples if hit(s["jd"], aliases))
        if c:
            stats.append({"skill": skill, "count": c, "rate": round(c / n, 3)})
    stats.sort(key=lambda x: (-x["count"], x["skill"]))

    out = {
        "family": args.family,
        "label": fam["label"],
        "sampled_at": time.strftime("%Y-%m-%d %H:%M"),
        "keywords": kws,
        "sample_size": n,
        "stats": stats,
        "samples": [{"title": s["title"], "company": s["company"], "jd": s["jd"][:1200]} for s in samples],
    }
    path = os.path.join(ROOT, "reports", f"survey_{args.family}.json")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)

    print(f"\n样本 {n} 条 JD → {path}")
    print(f"{'技能':<18}{'命中':>4}{'占比':>8}")
    for s in stats[:22]:
        print(f"{s['skill']:<18}{s['count']:>4}{s['rate']*100:>7.0f}%")


if __name__ == "__main__":
    main()
