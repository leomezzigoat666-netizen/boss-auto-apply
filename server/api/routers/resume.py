"""简历路由：生成/预览/在线同步/项目编辑（后两者须 confirm=true）。"""
import os

from fastapi import APIRouter
from fastapi.responses import FileResponse

from ...services import resume_service as svc, task_service
from ...data import repository as repo
from .. import deps
from ..schemas import (ResumeRenderRequest, ResumeRenderOut, ResumeSyncRequest,
                       ProjectsSyncRequest, TaskCreated)

router = APIRouter(prefix="/resume", tags=["resume"])


@router.post("/render", response_model=ResumeRenderOut)
def render(body: ResumeRenderRequest):
    try:
        out = svc.render(body.profile)
    except FileNotFoundError:
        deps.not_found("profile")
    return {"pdf_url": out["pdf_url"], "bytes": out["bytes"]}


@router.get("/preview")
def preview(profile: str = ""):
    return svc.preview(profile)


@router.get("/file/{profile}")
def resume_file(profile: str, type: str = "pdf"):
    # P2/CR-004：路径遍历防护——key 必须匹配已存在的 profile，文件名只取 basename。
    if repo.get_profile(profile) is None:
        deps.not_found("resume file")
    from ...config import REPORTS_DIR
    ext = "html" if type == "html" else "pdf"
    name = os.path.basename("resume_%s.%s" % (profile, ext))
    path = os.path.join(REPORTS_DIR, name)
    if not os.path.exists(path):
        deps.not_found("resume file")
    return FileResponse(path)


# ---- 长任务执行器：一次性注册，全部参数经 params 传入（CR-001/CR-002） ----

def _resume_sync_exec(task_id, params, log):
    """在线简历同步：confirm 已在 API 层校验；此处从 params 取 profile 执行。"""
    prof = repo.get_profile(params["profile"])
    if prof is None:
        raise KeyError("profile not found: %s" % params["profile"])
    log("INFO", "resume sync start profile=%s" % params["profile"])
    result = svc.sync_profile(prof["data"], confirm=True)
    log("INFO", "resume sync done profile=%s" % params["profile"])
    return result or {}


def _projects_sync_exec(task_id, params, log):
    prof = repo.get_profile(params["profile"])
    if prof is None:
        raise KeyError("profile not found: %s" % params["profile"])
    log("INFO", "projects sync start profile=%s" % params["profile"])
    result = svc.sync_projects(prof["data"], params.get("only"), confirm=True)
    log("INFO", "projects sync done profile=%s" % params["profile"])
    return result or {}


task_service.register("resume_sync", _resume_sync_exec)
task_service.register("projects_sync", _projects_sync_exec)


@router.post("/sync", response_model=TaskCreated)
def sync(body: ResumeSyncRequest):
    deps.verify_confirm(dry=False, confirm=body.confirm, require_confirm=True)
    if repo.get_profile(body.profile) is None:
        deps.not_found("profile")
    t = task_service.submit("resume_sync", body.profile, {"profile": body.profile})
    return {"task_id": t["id"]}


@router.post("/projects/sync", response_model=TaskCreated)
def projects_sync(body: ProjectsSyncRequest):
    deps.verify_confirm(dry=False, confirm=body.confirm, require_confirm=True)
    if repo.get_profile(body.profile) is None:
        deps.not_found("profile")
    t = task_service.submit("projects_sync", body.profile,
                            {"profile": body.profile, "only": body.only})
    return {"task_id": t["id"]}
