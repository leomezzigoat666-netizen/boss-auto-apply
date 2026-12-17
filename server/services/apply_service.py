"""投递服务：drain 编排；dry 默认 true，真实投递需 confirm（API 层已二次校验）。"""
from ..data import repository as repo
from ..engine import adapter


def enqueue(task_id, profile, limit=12, dry=True, job_ids=None):
    """由 task_service 调用：执行投递主循环。"""
    result = adapter.drain(
        profile=dict(profile, key=profile.get("key", "")),
        limit=limit,
        dry=bool(dry),
        job_ids=job_ids,
        repo=repo,
    )
    return result
