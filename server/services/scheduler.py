"""进程内调度器：守护线程每 5s 扫描 settings 中 enabled 定时任务并入队。

执行仍走 services → adapter 的同一条节流路径，复用 CDP 锁；单任务失败隔离。

CR-002 修复要点：scheduler 只负责 enqueue（经 task_service.submit），
不再 register / 不再用 lambda 捕获 profile 覆盖全局执行器。
所有运行参数（含 profile、dry、limit）经 params 传给一次性注册的执行器。
"""
import json
import threading
import time

from ..data import repository as repo
from . import task_service

SCAN_INTERVAL = 5
_SETTINGS_KEY = "scheduler_jobs"
_stop = threading.Event()
_thread = None
_config_lock = threading.Lock()  # P2/CR-007：配置读改写临界区加锁


def list_jobs():
    return json.loads(repo.get_setting(_SETTINGS_KEY, "[]"))


def _save_jobs(jobs):
    repo.set_setting(_SETTINGS_KEY, json.dumps(jobs, ensure_ascii=False))


def create_job(profile, type_, interval, limit, enabled=True):
    with _config_lock:
        jobs = list_jobs()
        jid = "sch_%s" % int(time.time() * 1000)
        jobs.append({"id": jid, "profile": profile, "type": type_,
                     "interval": int(interval), "limit": int(limit),
                     "enabled": bool(enabled), "last_run": 0})
        _save_jobs(jobs)
    return jid


def update_job(jid, **fields):
    with _config_lock:
        jobs = list_jobs()
        for j in jobs:
            if j["id"] == jid:
                for k in ("interval", "limit", "enabled", "profile", "type"):
                    if k in fields:
                        j[k] = fields[k]
                _save_jobs(jobs)
                return j
    return None


def delete_job(jid):
    with _config_lock:
        jobs = list_jobs()
        kept = [j for j in jobs if j["id"] != jid]
        _save_jobs(kept)
        return len(kept) != len(jobs)


def _run_job(job):
    """只 submit，不 register；profile/dry/limit 全部经 params 传递。"""
    prof = repo.get_profile(job["profile"])
    if prof is None:
        return
    if job["type"] == "collect":
        params = {"profile": job["profile"], "pages": 1}
        task_service.submit("collect", job["profile"], params)
    elif job["type"] == "drain":
        # 定时投递恒为 dry-run（红线）；显式带 profile，杜绝串用 API profile。
        params = {"profile": job["profile"], "limit": job["limit"],
                  "dry": True, "job_ids": None}
        task_service.submit("drain", job["profile"], params)


def _loop():
    while not _stop.is_set():
        try:
            now = time.time()
            with _config_lock:
                jobs = list_jobs()
                changed = False
                due = []
                for job in jobs:
                    if not job.get("enabled"):
                        continue
                    if now - job.get("last_run", 0) < job["interval"]:
                        continue
                    job["last_run"] = now
                    due.append(dict(job))
                    changed = True
                if changed:
                    _save_jobs(jobs)
            for job in due:
                try:
                    _run_job(job)
                except Exception:
                    pass  # 单任务失败隔离，不影响 Web 服务与其他任务（异常已由 task_service 记录）
        except Exception:
            pass
        _stop.wait(SCAN_INTERVAL)


def start():
    global _thread
    if _thread and _thread.is_alive():
        return
    _stop.clear()
    _thread = threading.Thread(target=_loop, name="scheduler", daemon=True)
    _thread.start()


def stop():
    _stop.set()
    if _thread:
        _thread.join(timeout=SCAN_INTERVAL + 1)


def reload():
    """下次扫描生效（配置存 settings，无需内存缓存刷新）。"""
    return list_jobs()
