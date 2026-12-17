"""调研路由：触发调研（返回 task_id）/ 结果列表 / 详情。"""
from fastapi import APIRouter

from ...services import survey_service as svc, task_service
from .. import deps
from ..schemas import SurveyRequest, SurveyOut, TaskCreated

router = APIRouter(prefix="/survey", tags=["survey"])


def _survey_exec(task_id, params, log):
    return {"research_id": svc.enqueue(
        task_id, params.get("profile", ""), params["family"],
        params.get("keywords"), params.get("limit", 25),
    )}


task_service.register("survey", _survey_exec)


@router.post("", response_model=TaskCreated)
def run_survey(body: SurveyRequest):
    params = {"family": body.family, "profile": body.profile,
              "keywords": body.keywords, "limit": body.limit}
    t = task_service.submit("survey", body.profile, params)
    return {"task_id": t["id"]}


@router.get("", response_model=list[dict])
def list_surveys(profile: str = ""):
    return svc.list_research(profile or None)


@router.get("/{rid}")
def get_survey(rid: int):
    d = svc.get_research(rid)
    if d is None:
        deps.not_found("research")
    return d
