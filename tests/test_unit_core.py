"""核心逻辑单测 + acceptance 覆盖。

覆盖：job_key 去重口径（复用 run_all）、任务状态机流转、
migrate JSON 导入幂等、SQL 事务回滚（write_record_with_job_status）、
红线静态检查（节流 0.5/0.8、CDP_LOCK、startswith(sent)、去重键复用）、
task.type 枚举一致性、CDP 锁覆盖、CDP_LOCK 串行化。
"""
import os
import re

import pytest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def _read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


# ---------------------------------------------------------------------------
# job_key 去重口径（对齐 src/run_all.py:23）
# ---------------------------------------------------------------------------
def test_job_key_matches_run_all():
    from server.data import repository as repo

    assert repo.job_key(" 字节 ", "AI  工程师") == ("字节", "AI工程师")
    assert repo.job_key(None, None) == ("", "")
    # 与 src.run_all.job_key 逐值一致
    import sys
    src = os.path.join(ROOT, "src")
    if src not in sys.path:
        sys.path.insert(0, src)
    import run_all
    for c, t in [(" 字节 ", "AI  工程师"), ("腾讯", "后端 开发"), ("", "x y")]:
        assert repo.job_key(c, t) == run_all.job_key(c, t)


def test_upsert_job_dedup(isolated_db):
    """同一 profile + 去重键 upsert 不新增行（jobs 唯一约束生效）。"""
    from server.data import repository as repo

    jid1 = repo.upsert_job("p", " 字节 ", "AI  工程师", status="pending")
    jid2 = repo.upsert_job("p", "字节", "AI工程师", status="done", result="ok")
    assert jid1 == jid2
    rows = repo.list_jobs(profile="p")
    assert len(rows) == 1
    assert rows[0]["status"] == "done"  # 冲突更新可变字段
    assert rows[0]["company"] == "字节"
    assert rows[0]["title_norm"] == "AI工程师"


# ---------------------------------------------------------------------------
# 任务状态机
# ---------------------------------------------------------------------------
def test_task_state_machine_allowed_transitions(isolated_db):
    from server.data import repository as repo
    from server.services import task_service

    tid = "t_sm_ok"
    repo.create_task(tid, "collect", "p")
    assert repo.get_task(tid)["status"] == "queued"
    task_service._transition(tid, "running")
    assert repo.get_task(tid)["status"] == "running"
    task_service._transition(tid, "succeeded", progress=100, result={"n": 1})
    final = repo.get_task(tid)
    assert final["status"] == "succeeded"
    assert final["progress"] == 100
    assert final["result"] == {"n": 1}
    assert final["finished"]


def test_task_state_machine_illegal_transition(isolated_db):
    from server.data import repository as repo
    from server.services import task_service

    tid = "t_sm_bad"
    repo.create_task(tid, "collect", "p")
    with pytest.raises(ValueError):
        task_service._transition(tid, "succeeded")  # queued 不能直接 succeeded
    task_service._transition(tid, "running")
    task_service._transition(tid, "failed", error="boom")
    with pytest.raises(ValueError):
        task_service._transition(tid, "running")  # failed 是终态
    assert repo.get_task(tid)["error"] == "boom"


# ---------------------------------------------------------------------------
# SQL 事务回滚
# ---------------------------------------------------------------------------
def test_write_record_with_job_status_rollback_on_error(isolated_db, monkeypatch):
    """事务内 UPDATE jobs 抛异常 → records 插入与 jobs 更新均回滚。"""
    from server.data import db, repository as repo

    jid = repo.upsert_job("p", "字节", "AI工程师", status="pending")

    # sqlite3.Connection 无法直接 patch 方法；用代理连接仅拦截 UPDATE jobs 抛错。
    real_conn = db.get_db()

    class FailingConn:
        def __init__(self, real):
            self._real = real

        def execute(self, sql, *args):
            if "UPDATE jobs" in sql:
                raise RuntimeError("simulated db error")
            return self._real.execute(sql, *args)

        def commit(self):
            return self._real.commit()

        def rollback(self):
            return self._real.rollback()

    with monkeypatch.context() as m:
        m.setattr(repo, "get_db", lambda: FailingConn(real_conn))
        with pytest.raises(RuntimeError):
            repo.write_record_with_job_status(
                "p", "AI工程师", "AI工程师", "字节", "http://x", True, "sent-ok", job_id=jid,
            )

    # 连接已 rollback：无 records 落库，jobs 仍 pending
    assert repo.list_records() == []
    assert repo.list_jobs(profile="p")[0]["status"] == "pending"


def test_write_record_with_job_status_commit(isolated_db):
    """成功路径：records 落库 + jobs 置 done 同事务生效。"""
    from server.data import repository as repo

    jid = repo.upsert_job("p", "字节", "AI工程师", status="pending")
    repo.write_record_with_job_status(
        "p", "AI工程师", "AI工程师", "字节", "http://x", True, "sent-ok", job_id=jid,
    )
    assert len(repo.list_records()) == 1
    assert repo.list_jobs(profile="p")[0]["status"] == "done"
    assert ("字节", "AI工程师") in repo.get_done_keys("p")


# ---------------------------------------------------------------------------
# migrate JSON 导入幂等
# ---------------------------------------------------------------------------
def test_migrate_pools_is_idempotent(isolated_db, tmp_path, monkeypatch):
    """pool_*.json 连续导入两次，jobs 不增行。"""
    from server.data import migrate, repository as repo

    pool = tmp_path / "pool_ai_app.json"
    pool.write_text(
        '{"jobs":[{"company":" 字节 ","title":"AI  工程师","status":"pending"},'
        '{"company":"腾讯","title":"后端开发","status":"done"}]}',
        encoding="utf-8",
    )
    monkeypatch.setattr(migrate, "REPORTS_DIR", str(tmp_path))
    monkeypatch.setattr(migrate, "PROFILES_DIR", str(tmp_path / "no_profiles"))

    n1 = migrate.migrate_pools()
    c1 = len(repo.list_jobs(limit=100))
    n2 = migrate.migrate_pools()
    c2 = len(repo.list_jobs(limit=100))
    assert c1 == c2 == 2, "重复导入产生了重复行: c1=%s c2=%s n1=%s n2=%s" % (c1, c2, n1, n2)
    assert repo.list_jobs(limit=100)[0]["company"] in ("字节", "腾讯")


# ---------------------------------------------------------------------------
# 红线静态检查（源码级，非运行期行为）
# ---------------------------------------------------------------------------
def test_redline_throttle_constants():
    from server import config
    assert config.SEARCH_THROTTLE_SEC == 0.5
    assert config.APPLY_THROTTLE_SEC == 0.8
    assert config.MAX_CONSECUTIVE_FAILS == 4
    assert config.HOST == "127.0.0.1"


def test_redline_source_patterns():
    adapter = _read("server/engine/adapter.py")
    assert "time.sleep(SEARCH_THROTTLE_SEC)" in adapter
    assert "time.sleep(APPLY_THROTTLE_SEC)" in adapter
    assert 'ok = res.startswith("sent")' in adapter
    assert "job_key = _run_all.job_key" in adapter, "去重键未复用 run_all.job_key"
    assert "failed >= MAX_CONSECUTIVE_FAILS" in adapter
    assert "if dry:" in adapter and "continue" in adapter  # dry 不计成功失败


def test_cdp_lock_covers_page_operations():
    adapter = _read("server/engine/adapter.py")
    # 所有页面操作均持锁：collect / survey_samples / resume_sync / resume_sync_projects / apply_one
    assert adapter.count("with CDP_LOCK:") >= 4
    assert "CDP_LOCK = threading.Lock()" in adapter
    assert re.search(r"def new_browser\(\):", adapter), "new_browser 仅建实例（CR-006）"
    assert not re.search(r"def search_cards\s*\(", adapter), "无锁 CDP 直连入口应已删除（CR-006）"


def test_task_type_enum_consistency():
    from server import config
    from server.api.schemas import TaskType
    assert set(TaskType.__args__) == set(config.TASK_TYPES) == {
        "collect", "drain", "survey", "resume_sync", "projects_sync",
    }


def test_src_and_cdp_reused_unmodified():
    """红线：src/*.py 与 cdp.cjs 在本需求中零 diff（git 可用时校验）。"""
    import subprocess
    try:
        out = subprocess.run(
            ["git", "diff", "--stat", "--", "src/", "cdp.cjs"],
            cwd=ROOT, capture_output=True, text=True, timeout=15,
        )
    except Exception as e:  # git 不可用则跳过，不伪造通过
        pytest.skip("git 不可用: %s" % e)
    assert out.stdout.strip() == "", "src/ 或 cdp.cjs 被修改:\n%s" % out.stdout
