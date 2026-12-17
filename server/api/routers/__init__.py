"""资源化路由集合。"""
from . import system, profiles, jobs, apply, tasks, logs, resume, survey, scheduler

ROUTERS = [
    system.router,
    profiles.router,
    jobs.router,
    apply.router,
    tasks.router,
    logs.router,
    resume.router,
    survey.router,
    scheduler.router,
]

__all__ = ["ROUTERS"]
