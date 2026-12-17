"""JD 解析 + 定制话术生成（按岗位族 profile 决定侧重）。"""
import hashlib
import json
import os
import random
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
USED = os.path.join(ROOT, "reports", "used_greetings.json")

# 技术词 → 「实操短句」（示例默认值，可在 profile["phrases"] 里覆盖成自己的表述）
SKILL_DO = {
    "rag": "了解 RAG 检索、重排与上下文压缩链路",
    "rerank": "了解重排与相似度打分",
    "embedding": "了解 Embedding 召回与阈值调优",
    "compress": "了解上下文压缩与 Token 预算",
    "eval": "了解评测集构建与指标对比",
    "prompt": "了解 Prompt 设计与兜底校验",
    "agent": "了解 Agent 多步任务编排",
    "python": "能用 Python 编写接口服务与批处理脚本",
    "data": "了解数据清洗、校验与入库流程",
    "mysql": "了解 MySQL 联表查询与索引",
    "sql": "能用 SQL 造数据、查日志",
    "redis": "了解 Redis 任务队列与缓存",
    "fastapi": "能用 FastAPI 搭建接口层",
    "docker": "了解 Docker 镜像构建与部署",
    "pytest": "能写 Pytest 接口与边界用例",
    "llm": "了解大模型 API 接入与适配",
    "langchain": "了解 LangChain 多步流程编排",
}

# JD 中文能力要求 → 技术词
ABILITY_MAP = {
    "检索": "rag", "召回": "rag", "重排": "rerank", "向量": "embedding",
    "评测": "eval", "评估": "eval", "指标": "eval", "效果": "eval",
    "提示词": "prompt", "prompt": "prompt", "对齐": "prompt",
    "agent": "agent", "智能体": "agent", "编排": "agent",
    "python": "python", "脚本": "python",
    "数据清洗": "data", "数据处理": "data", "语料": "data", "标注": "data",
    "数据库": "mysql", "sql": "sql",
    "缓存": "redis", "队列": "redis",
    "接口": "fastapi", "服务": "fastapi", "后端": "fastapi",
    "部署": "docker", "容器": "docker",
    "测试": "pytest",
    "大模型": "llm", "llm": "llm",
    "langchain": "langchain",
    # 嵌入式族（不影响其他族：table 里没有对应 key 时会被过滤掉）
    "嵌入式": "mcu", "单片机": "mcu", "stm32": "mcu", "nrf52": "mcu", "mcu": "mcu",
    "rtos": "rtos", "freertos": "rtos", "实时操作系统": "rtos",
    "i2c": "bus", "spi": "bus", "uart": "bus", "can": "bus", "串口": "bus", "总线": "bus",
    "驱动": "linux", "内核": "linux", "bsp": "linux", "嵌入式linux": "linux",
    "示波器": "debug", "逻辑分析仪": "debug", "jtag": "debug", "swd": "debug",
    "原理图": "pcb", "pcb": "pcb", "电路": "pcb",
    "传感器": "sensor", "makefile": "tool", "cmake": "tool", "交叉编译": "tool",
    "图像": "img", "opencv": "img", "视觉": "img",
}

TEMPLATES3 = [
    "您好。{a}，{b}，{c}。方便看看我的简历吗？",
    "您好，{a}，{b}，{c}。简历上还有细节，方便的话可以看看。",
]
TEMPLATES2 = [
    "您好。{a}，{b}。方便看看我的简历吗？",
    "您好，{a}；{b}。简历方便您看下吗？",
    "您好。{a}，{b}。想请您看看是否匹配。",
    "您好。{a}；{b}。如果方向合适，想跟您聊聊具体做什么。",
]


def _load_used():
    try:
        with open(USED, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return []


def _save_used(items):
    os.makedirs(os.path.dirname(USED), exist_ok=True)
    with open(USED, "w", encoding="utf-8") as f:
        json.dump(items[-500:], f, ensure_ascii=False, indent=1)


def parse_jd(text):
    t = (text or "").lower()
    hits = set()
    for k in SKILL_DO:
        if k in t:
            hits.add(k)
    for cn, k in ABILITY_MAP.items():
        if cn in t:
            hits.add(k)
    return hits


def make_greeting(jd_text, profile, job_title="", limit=150):
    """按 JD 命中挑 2~3 条互不重复的实操短句，模板轮换 + 去重。

    短语表优先取 profile["phrases"]，没有才用默认的 AI 应用词表——
    换族时只需要在 profile 里给一份新的短句，不用改代码。
    """
    table = profile.get("phrases") or SKILL_DO
    focus = profile.get("greeting_focus") or list(table)
    hits = parse_jd(jd_text)
    ordered = [k for k in focus if k in hits]
    extra = [k for k in hits if k not in ordered]

    picked = []
    for k in ordered + extra:
        if k in table and table[k] not in [table[x] for x in picked]:
            picked.append(k)
        if len(picked) >= 3:
            break
    if len(picked) < 3:
        # JD 没命中（或命中太少）时，随机补足到 3 句：
        # 固定取前两条会让所有打招呼都变成同一句话。
        rest = [k for k in focus if k in table and k not in picked]
        random.shuffle(rest)
        for k in rest:
            picked.append(k)
            if len(picked) >= 3:
                break

    phrases = [table[k] for k in picked]
    used = set(_load_used())

    candidates = []
    if len(phrases) >= 3:
        p = phrases[:3]
        for tpl in TEMPLATES3:
            for rot in range(3):
                q = p[rot:] + p[:rot]
                txt = tpl.format(a=q[0], b=q[1], c=q[2])
                if len(txt) <= limit:
                    candidates.append(txt)
    if len(phrases) >= 2:
        for tpl in TEMPLATES2:
            for rot in range(2):
                q = phrases[rot:] + phrases[:rot]
                txt = tpl.format(a=q[0], b=q[1])
                if len(txt) <= limit:
                    candidates.append(txt)
    if not candidates:
        candidates = [f"您好。{phrases[0]}。方便看看我的简历吗？"]

    fresh = [c for c in candidates if c not in used]
    pick = random.choice(fresh) if fresh else candidates[0]
    used.add(pick)
    _save_used(list(used))
    return pick
