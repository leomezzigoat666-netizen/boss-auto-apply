"""岗位池路由：列表/统计/收集（长任务返回 task_id）。"""
from fastapi import APIRouter

from ...data import repository as repo
from ...services import task_service, profile_service as psvc
from .. import deps
from ..schemas import CollectRequest, JobOut, JobStats, TaskCreated

router = APIRouter(prefix="/jobs", tags=["jobs"])


@router.get("", response_model=list[JobOut])
def list_jobs(profile: str = "", status: str = "", limit: int = 50, offset: int = 0):
    try:
        return repo.list_jobs(profile or None, status or None, limit, offset)
    except ValueError as e:
        deps.fail(400, str(e), deps.CODES.VALIDATION)


@router.get("/stats", response_model=JobStats)
def job_stats(profile: str = ""):
    return repo.job_stats(profile or None)


def _collect_exec(task_id, params, log):
    from ...services import collect_service
    key = params["profile"]
    prof = psvc.get_profile(key)
    if prof is None:
        deps.not_found("profile")
    return collect_service.enqueue(
        task_id, prof["data"],
        cities=params.get("cities"), queries=params.get("queries"), pages=params.get("pages", 1),
    )


task_service.register("collect", _collect_exec)


@router.post("/collect", response_model=TaskCreated)
def collect(body: CollectRequest):
    prof = psvc.get_profile(body.profile)
    if prof is None:
        deps.not_found("profile")
    t = task_service.submit(
        "collect", body.profile,
        {"profile": body.profile, "cities": body.cities, "queries": body.queries, "pages": body.pages},
    )
    return {"task_id": t["id"]}
