"""CODE-REVIEW 修复的集成回归（CR-001 / CR-002）。

CR-001: resume/sync 与 projects/sync 返回真实入库、可轮询至终态的 task_id。
CR-002: 定时任务与 API 真实投递交叉触发后，dry/profile/job_ids 不被执行器覆盖串改；
        register 幂等；scheduler 只 submit 不 register；定时 drain 恒 dry=True。

全程 mock CDP / 引擎，绝不触碰真机（默认 dry/虚构数据）。
"""
import os

import pytest

from conftest import poll_task

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


# ---------------------------------------------------------------------------
# CR-001：resume 长任务返回真实可轮询 task_id
# ---------------------------------------------------------------------------
def test_resume_sync_task_pollable(client, profile, monkeypatch):
    """POST /api/resume/sync {confirm:true} → task 可 GET 至 succeeded，type=resume_sync。"""
    from server.services import resume_service

    calls = {"n": 0}

    def fake_sync(profile_data, confirm=False):
        calls["n"] += 1
        assert confirm is True
        return {"stage": "sync", "ok": True}

    monkeypatch.setattr(resume_service, "sync_profile", fake_sync)

    r = client.post("/api/resume/sync", json={"profile": profile, "confirm": True})
    assert r.status_code == 200, r.text
    tid = r.json()["task_id"]
    assert isinstance(tid, str) and tid

    final = poll_task(client, tid)
    assert final["status"] == "succeeded", final
    assert final["type"] == "resume_sync", final
    assert final["result"]["stage"] == "sync"
    assert final["error"] == ""
    assert calls["n"] == 1

    # 任务日志有留痕（CR-001 消除裸线程空 except）
    logs = client.get("/api/logs", params={"task_id": tid}).json()
    assert any("resume sync start" in x["line"] for x in logs)
    assert any("succeeded" in x["line"] for x in logs)


def test_projects_sync_task_pollable(client, profile, monkeypatch):
    """POST /api/resume/projects/sync → type=projects_sync，result/only 正确。"""
    from server.services import resume_service

    seen = {}

    def fake_projects(profile_data, only=None, confirm=False):
        seen["only"] = only
        seen["confirm"] = confirm
        return {"stage": "projects", "count": 2}

    monkeypatch.setattr(resume_service, "sync_projects", fake_projects)

    r = client.post(
        "/api/resume/projects/sync",
        json={"profile": profile, "only": ["项目A"], "confirm": True},
    )
    assert r.status_code == 200, r.text
    tid = r.json()["task_id"]
    final = poll_task(client, tid)
    assert final["status"] == "succeeded", final
    assert final["type"] == "projects_sync", final
    assert final["result"]["stage"] == "projects"
    assert seen == {"only": ["项目A"], "confirm": True}


@pytest.mark.parametrize("path", ["/api/resume/sync", "/api/resume/projects/sync"])
def test_resume_sync_requires_confirm(client, profile, path):
    """危险操作无 confirm → 400 ERR_CONFIRM_REQUIRED，且不建 task。"""
    from server.data import repository as repo

    before = len(repo.list_tasks(100, 0))
    r = client.post(path, json={"profile": profile})
    assert r.status_code == 400, r.text
    assert r.json()["code"] == "ERR_CONFIRM_REQUIRED"
    assert len(repo.list_tasks(100, 0)) == before


def test_resume_sync_unknown_profile_404(client, monkeypatch):
    from server.services import resume_service

    monkeypatch.setattr(resume_service, "sync_profile", lambda *a, **k: {})
    r = client.post("/api/resume/sync", json={"profile": "not_exist", "confirm": True})
    assert r.status_code == 404
    assert r.json()["code"] == "ERR_NOT_FOUND"


# ---------------------------------------------------------------------------
# CR-002：scheduler / API 参数隔离
# ---------------------------------------------------------------------------
def test_register_is_idempotent(isolated_db):
    """同一 type 重复 register 不能覆盖已注册执行器（结构性杜绝 CR-002）。"""
    from server.services import task_service

    existing = {k: v for k, v in task_service._executors.items()}
    assert "drain" in existing and "collect" in existing  # 路由导入时一次性注册

    marker = object()
    returned = task_service.register("drain", marker)
    assert returned is existing["drain"], "register 覆盖了已有 drain 执行器"
    assert task_service._executors["drain"] is existing["drain"]


def test_scheduler_only_submits_and_drain_always_dry(isolated_db, monkeypatch):
    """scheduler._run_job drain：只 submit 不 register，params 恒 dry=True + profile。"""
    from server.data import repository as repo
    from server.services import scheduler, task_service

    repo.upsert_profile("sched_profile", "调度", {"key": "sched_profile", "queries": ["x"]})

    submits, registers = [], []

    monkeypatch.setattr(
        task_service, "submit",
        lambda t, prof, params: submits.append((t, prof, dict(params))) or {"id": "x"},
    )
    monkeypatch.setattr(
        task_service, "register",
        lambda t, fn: registers.append((t, fn)),
    )

    scheduler._run_job({
        "id": "sch_1", "profile": "sched_profile", "type": "drain",
        "interval": 300, "limit": 7, "enabled": True, "last_run": 0,
    })

    assert registers == [], "scheduler 不应调用 register"
    assert len(submits) == 1
    t, prof, params = submits[0]
    assert t == "drain"
    assert prof == "sched_profile"
    assert params["profile"] == "sched_profile"
    assert params["limit"] == 7
    assert params["dry"] is True
    assert params["job_ids"] is None


def test_cross_trigger_dry_profile_jobids_isolated(client, isolated_db, monkeypatch):
    """先调度 drain 再 API 真实投递：引擎侧 dry/profile/job_ids 不串改。"""
    from server.data import repository as repo
    from server.services import scheduler, task_service, apply_service

    repo.upsert_profile("sched_profile", "调度", {
        "key": "sched_profile", "queries": ["x"], "cities": ["深圳"],
    })
    repo.upsert_profile("api_profile", "投递", {
        "key": "api_profile", "queries": ["y"], "cities": ["深圳"],
    })

    # 记录每次 submit 的 profile_key（CR-06 多 profile 隔离证据）
    submit_keys = []
    real_submit = task_service.submit

    def wrapped_submit(type_, profile_key, params):
        t = real_submit(type_, profile_key, params)
        submit_keys.append((type_, profile_key))
        return t

    monkeypatch.setattr(task_service, "submit", wrapped_submit)

    # 在引擎入口捕获真实参数；返回哨兵避免真机 CDP
    engine_calls = []

    def fake_enqueue(task_id, profile, limit=12, dry=True, job_ids=None):
        engine_calls.append({
            "dry": bool(dry),
            "profile_key": (profile or {}).get("key"),
            "job_ids": job_ids,
            "limit": limit,
        })
        return {"sent": 0, "failed": 0, "aborted": False, "items": []}

    monkeypatch.setattr(apply_service, "enqueue", fake_enqueue)

    # 1) 先触发调度 drain（恒 dry=True、sched_profile）
    scheduler._run_job({
        "id": "sch_1", "profile": "sched_profile", "type": "drain",
        "interval": 300, "limit": 7, "enabled": True, "last_run": 0,
    })
    # 调度任务经 wrapped_submit 入库，取最近一条 drain 任务轮询到终态
    sched_tid = repo.list_tasks(100, 0)[0]["id"]
    sfinal = poll_task(client, sched_tid)
    assert sfinal["status"] == "succeeded", sfinal

    # 2) 再走 API 真实投递（dry=false、confirm=true、api_profile、job_ids=[9,8]）
    r = client.post("/api/apply", json={
        "profile": "api_profile", "dry": False, "confirm": True, "job_ids": [9, 8],
    })
    assert r.status_code == 200, r.text
    tid = r.json()["task_id"]
    afinal = poll_task(client, tid)
    assert afinal["status"] == "succeeded", afinal

    # 两次 submit 的 profile_key 各自独立，未串用
    assert ("drain", "sched_profile") in submit_keys
    assert ("drain", "api_profile") in submit_keys

    # 引擎侧：调度调用恒 dry、无 job_ids；API 调用 dry=False 且用请求 profile/job_ids
    assert len(engine_calls) == 2, engine_calls
    sched_call, api_call = engine_calls[0], engine_calls[1]
    assert sched_call["dry"] is True
    assert sched_call["profile_key"] == "sched_profile"
    assert sched_call["job_ids"] is None
    assert api_call["dry"] is False, "API 真实投递被静默降级为 dry（CR-002 回归）"
    assert api_call["profile_key"] == "api_profile", "API profile 被调度 profile 串改"
    assert api_call["job_ids"] == [9, 8], "API job_ids 被串改"


def test_apply_requires_confirm_for_real投递(client, profile, monkeypatch):
    """dry=false 无 confirm → 400；默认 dry=true 无 confirm 放行。"""
    from server.services import apply_service

    monkeypatch.setattr(
        apply_service, "enqueue",
        lambda *a, **k: {"sent": 0, "failed": 0, "aborted": False, "items": []},
    )
    r = client.post("/api/apply", json={"profile": profile, "dry": False})
    assert r.status_code == 400
    assert r.json()["code"] == "ERR_CONFIRM_REQUIRED"

    # 默认 dry=true 无需 confirm
    r2 = client.post("/api/apply", json={"profile": profile})
    assert r2.status_code == 200, r2.text
    final = poll_task(client, r2.json()["task_id"])
    assert final["status"] == "succeeded"
    assert final["type"] == "drain"
