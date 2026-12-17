"""任务路由：列表/详情/取消/stream（SSE 首期返回 501）。"""
from fastapi import APIRouter

from ...services import task_service
from .. import deps
from ..schemas import TaskOut, TaskCreated

router = APIRouter(prefix="/tasks", tags=["tasks"])


@router.get("", response_model=list[TaskOut])
def list_tasks(limit: int = 50, offset: int = 0):
    return task_service.list_tasks(limit, offset)


@router.get("/{task_id}", response_model=TaskOut)
def get_task(task_id: str):
    t = task_service.get(task_id)
    if t is None:
        deps.not_found("task")
    return t


@router.post("/{task_id}/cancel", response_model=TaskOut)
def cancel_task(task_id: str):
    t = task_service.cancel(task_id)
    if t is None:
        deps.not_found("task")
    return t


@router.get("/{task_id}/stream")
def stream(task_id: str):
    deps.fail(501, "SSE 流式首期未实现，请轮询 GET /api/tasks/{id}", deps.CODES.NOT_IMPLEMENTED)
