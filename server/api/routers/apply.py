"""投递路由：POST /api/apply（默认 dry，真实投递须 confirm=true）。"""
from fastapi import APIRouter

from ...services import task_service, profile_service as psvc
from .. import deps
from ..schemas import ApplyRequest, TaskCreated

router = APIRouter(prefix="/apply", tags=["apply"])


def _drain_exec(task_id, params, log):
    from ...services import apply_service
    key = params["profile"]
    prof = psvc.get_profile(key)
    if prof is None:
        deps.not_found("profile")
    return apply_service.enqueue(
        task_id, prof["data"], limit=params.get("limit", 12),
        dry=params.get("dry", True), job_ids=params.get("job_ids"),
    )


task_service.register("drain", _drain_exec)


@router.post("", response_model=TaskCreated)
def apply(body: ApplyRequest):
    # 红线：dry=false 必须 confirm=true（统一错误体）
    deps.verify_confirm(dry=body.dry, confirm=body.confirm)
    prof = psvc.get_profile(body.profile)
    if prof is None:
        deps.not_found("profile")
    # dry / profile / job_ids 全部经 params 传递；执行器按 type 一次性注册，不被 scheduler 覆盖。
    params = {"profile": body.profile, "limit": body.limit, "dry": body.dry,
              "job_ids": body.job_ids}
    t = task_service.submit("drain", body.profile, params)
    return {"task_id": t["id"]}
