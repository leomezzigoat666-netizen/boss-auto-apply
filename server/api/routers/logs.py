"""日志路由：按 task_id 读取任务日志文件条目。"""
from fastapi import APIRouter

from ...services import task_service
from ..schemas import LogEntry

router = APIRouter(prefix="/logs", tags=["logs"])


@router.get("", response_model=list[LogEntry])
def logs(task_id: str = "", level: str = "", limit: int = 200):
    if not task_id:
        return []
    lines = task_service.read_log(task_id, limit)
    if level:
        lines = [l for l in lines if ("[%s]" % level.upper()) in l]
    return [{"line": l} for l in lines]
