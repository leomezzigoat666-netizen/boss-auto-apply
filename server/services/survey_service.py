"""JD 调研服务：委托 survey_jd 的统计逻辑，抽为可调用纯函数 analyze(samples, sdict)。

算法与 src/survey_jd.py:208-213 完全一致：count=命中数，rate=round(c/n,3)，
排序 key=(-count, skill)。不改动 main 的计算结果。
"""
import time

from ..data import repository as repo
from ..engine import adapter


def analyze(samples, sdict):
    """纯函数：给定样本与技能词典，返回 [{skill,count,rate}, ...]。"""
    n = len(samples)
    if not n:
        return []
    stats = []
    for skill, aliases in sdict.items():
        c = sum(1 for s in samples if adapter.survey_hit(s["jd"], aliases))
        if c:
            stats.append({"skill": skill, "count": c, "rate": round(c / n, 3)})
    stats.sort(key=lambda x: (-x["count"], x["skill"]))
    return stats


def skill_dict(family="ai_app"):
    return adapter.survey_skill_dict(family)


def enqueue(task_id, profile_key, family, keywords=None, limit=25):
    """采集 JD 样本并分析，落 research 表。返回研究记录 id。"""
    sdict = adapter.survey_skill_dict(family)
    samples = adapter.survey_samples(family, keywords, limit)
    stats = analyze(samples, sdict)
    payload = {
        "sampled_at": time.strftime("%Y-%m-%d %H:%M"),
        "keywords": keywords or [],
        "sample_size": len(samples),
        "stats": stats,
        "samples": samples,
    }
    return repo.save_research(profile_key, family, payload)


def list_research(profile=None):
    return repo.list_research(profile)


def get_research(rid):
    return repo.get_research(rid)
