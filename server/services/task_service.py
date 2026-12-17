"""任务状态机服务：建 task、执行、日志落文件、流转 status。

状态：queued→running→succeeded/failed/cancelled。非法流转在 finish 层拒绝。
"""
import json
import os
import time
import uuid
import threading

from ..data import repository as repo
from ..config import TASK_LOGS_DIR

# 合法流转：当前状态 -> 允许进入的状态
_ALLOWED = {
    "queued": {"running", "cancelled"},
    "running": {"succeeded", "failed", "cancelled"},
    "succeeded": set(),
    "failed": set(),
    "cancelled": set(),
}

_executors = {}  # type -> callable(task_id, params, logger)
_registry_lock = threading.Lock()


def register(type_, executor):
    """注册任务执行器：executor(task_id, params, log) -> result dict。

    幂等：同一 type 只允许注册一次，重复调用忽略后到者。
    这样任何触发方都无法用 lambda 覆盖已注册的执行器（杜绝 CR-002 类串扰）。
    """
    with _registry_lock:
        if type_ in _executors:
            return _executors[type_]
        _executors[type_] = executor
        return executor


def submit(type_, profile_key, params):
    """统一长任务提交入口：建 task + 后台 _execute，返回 task dict。

    所有触发方（API 路由、scheduler）都走这里，确保：
    - task 真实入库、可用 GET /api/tasks/{id} 轮询；
    - 运行参数全部经 params 传递，执行器只从 params 取值；
    - 失败由 _execute 统一写 task.error + 日志，不再有裸线程空 except。
    """
    p = dict(params or {})
    t = enqueue(type_, profile_key, p, run_inline=False)
    threading.Thread(
        target=_execute,
        args=(t["id"], type_, p, _Logger(t["log_path"])),
        daemon=True,
    ).start()
    return t


def _log_path(task_id):
    return os.path.join(TASK_LOGS_DIR, "%s.log" % task_id)


class _Logger:
    def __init__(self, path):
        self.path = path
        os.makedirs(os.path.dirname(path), exist_ok=True)

    def __call__(self, level, msg):
        line = "%s [%s] %s" % (time.strftime("%Y-%m-%d %H:%M:%S"), level, msg)
        with open(self.path, "a", encoding="utf-8") as f:
            f.write(line + "\n")


def _transition(task_id, to, **extra):
    cur = repo.get_task(task_id)
    if cur is None:
        raise KeyError("task not found: %s" % task_id)
    if to not in _ALLOWED.get(cur["status"], set()):
        raise ValueError("illegal transition %s -> %s" % (cur["status"], to))
    fields = dict(extra)
    fields["status"] = to
    if to == "running":
        fields["started"] = time.strftime("%Y-%m-%d %H:%M:%S")
    if to in ("succeeded", "failed", "cancelled"):
        fields["finished"] = time.strftime("%Y-%m-%d %H:%M:%S")
    repo.update_task(task_id, **fields)


def enqueue(type_, profile_key="", params=None, run_inline=True):
    """新建 task 并按需要内联执行；返回 task dict。"""
    task_id = uuid.uuid4().hex[:12]
    repo.create_task(task_id, type_, profile_key, params or {})
    repo.update_task(task_id, log_path=_log_path(task_id),
                     total=int((params or {}).get("limit", 0)) or 0)
    logger = _Logger(_log_path(task_id))
    logger("INFO", "task %s enqueued type=%s" % (task_id, type_))

    if run_inline:
        _execute(task_id, type_, params or {}, logger)
    return repo.get_task(task_id)


def _execute(task_id, type_, params, logger):
    try:
        _transition(task_id, "running")
        with _registry_lock:
            executor = _executors.get(type_)
        if executor is None:
            raise ValueError("no executor for type=%s" % type_)
        result = executor(task_id, params, logger)
        _transition(task_id, "succeeded", progress=100, result=result or {})
        logger("INFO", "task %s succeeded" % task_id)
    except Exception as e:
        _transition(task_id, "failed", error="%s:%s" % (type(e).__name__, str(e)))
        logger("ERROR", "task %s failed: %s: %s" % (task_id, type(e).__name__, str(e)))


def cancel(task_id):
    cur = repo.get_task(task_id)
    if cur is None:
        return None
    if cur["status"] in ("queued", "running"):
        repo.update_task(task_id, status="cancelled", finished=time.strftime("%Y-%m-%d %H:%M:%S"))
    return repo.get_task(task_id)


def get(task_id):
    return repo.get_task(task_id)


def list_tasks(limit=50, offset=0):
    return repo.list_tasks(limit, offset)


def read_log(task_id, limit=200):
    cur = repo.get_task(task_id)
    if cur is None:
        return []
    path = cur.get("log_path") or _log_path(task_id)
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        lines = f.readlines()
    return [l.rstrip("\n") for l in lines[-int(limit):]]
