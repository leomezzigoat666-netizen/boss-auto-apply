"""收集服务：把 adapter.collect 包装为可入队任务，参数来自 API。"""
from ..data import repository as repo
from ..engine import adapter


def enqueue(task_id, profile, cities=None, queries=None, pages=1):
    """由 task_service 调用：实际执行收集，返回统计字典。写入 job 池由 adapter 完成。"""
    prof_key = profile.get("key", "")
    added = adapter.collect(
        keywords=queries if queries is not None else profile.get("queries", []),
        cities=cities if cities is not None else profile.get("cities", ["深圳"]),
        pages=pages or 1,
        profile=dict(profile, key=prof_key),
        repo=repo,
    )
    return {"added": added}


def run(profile, cities=None, queries=None, pages=1, log=None):
    """直接执行（供调度/测试复用）；log 为可写回调。"""
    return enqueue("sync", profile, cities, queries, pages)
