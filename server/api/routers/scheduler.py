"""定时任务路由：列表/新建/更新启停/删除。"""
from fastapi import APIRouter

from ...services import scheduler as svc
from ..schemas import SchedulerCreate, SchedulerOut

router = APIRouter(prefix="/scheduler", tags=["scheduler"])


@router.get("", response_model=list[SchedulerOut])
def list_jobs():
    return svc.list_jobs()


@router.post("", response_model=SchedulerOut)
def create_job(body: SchedulerCreate):
    jid = svc.create_job(body.profile, body.type, body.interval, body.limit, body.enabled)
    for j in svc.list_jobs():
        if j["id"] == jid:
            return j
    return {"id": jid, "profile": body.profile, "type": body.type,
            "interval": body.interval, "limit": body.limit, "enabled": body.enabled}


@router.put("/{jid}", response_model=SchedulerOut)
def update_job(jid: str, body: SchedulerCreate):
    j = svc.update_job(jid, profile=body.profile, type=body.type,
                       interval=body.interval, limit=body.limit, enabled=body.enabled)
    if j is None:
        from .. import deps
        deps.not_found("scheduler job")
    return j


@router.delete("/{jid}")
def delete_job(jid: str):
    return {"deleted": svc.delete_job(jid)}
