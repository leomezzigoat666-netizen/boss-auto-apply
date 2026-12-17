"""Profile 路由：列表/新建/详情/更新/删除/切换 current。"""
from fastapi import APIRouter

from ...data import repository as repo
from ...services import profile_service as svc
from .. import deps
from ..schemas import ProfileCreate, ProfileOut, ProfileSummary

router = APIRouter(prefix="/profiles", tags=["profiles"])


@router.get("", response_model=list[ProfileSummary])
def list_profiles():
    return svc.list_profiles()


@router.post("", response_model=ProfileOut)
def create_profile(body: ProfileCreate):
    try:
        return svc.create_profile(body.key, body.label, body.data)
    except svc.ProfileValidationError as e:
        deps.fail(400, str(e), deps.CODES.VALIDATION)


@router.get("/{key}", response_model=ProfileOut)
def get_profile(key: str):
    d = svc.get_profile(key)
    if d is None:
        deps.not_found("profile")
    return d


@router.put("/{key}", response_model=ProfileOut)
def update_profile(key: str, body: ProfileCreate):
    try:
        return svc.update_profile(key, body.data if body.data else {"key": key, "label": body.label})
    except svc.ProfileValidationError as e:
        deps.fail(400, str(e), deps.CODES.VALIDATION)


@router.delete("/{key}")
def delete_profile(key: str):
    return {"deleted": svc.delete_profile(key)}


@router.post("/{key}/activate", response_model=ProfileOut)
def activate(key: str):
    try:
        svc.activate(key)
    except svc.ProfileValidationError as e:
        deps.fail(404, str(e), deps.CODES.NOT_FOUND)
    return svc.get_profile(key)
