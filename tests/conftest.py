"""pytest 公共夹具：临时 SQLite 隔离、客户端、profile、任务轮询、引擎 mock。

设计约束（沿用项目实际栈，不引入新框架）：
- 项目原无测试体系；本机 Python 3.14 已装 pytest/httpx/fastapi/pydantic。
- db.py 用模块级 DB_PATH + threading.local 连接，必须在 every test 前 patch
  db.DB_PATH 到 tmp 库并 init_db，避免污染真实 workstation.db。
- task_service.TASK_LOGS_DIR 亦为模块级绑定，patch 到 tmp 避免写真实 reports/tasks。
- submit() 走后台守护线程，failed/succeeded 需轮询终态。
- 真实 CDP 投递/简历同步一律 mock，绝不触碰真机（红线：默认 dry/mock）。
"""
import os
import sys
import time

import pytest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

_TERMINAL = {"succeeded", "failed", "cancelled"}


@pytest.fixture
def isolated_db(tmp_path, monkeypatch):
    """把 DB 与任务日志重定向到临时目录，建表后交付。"""
    from server.data import db
    from server.services import task_service

    # 关闭可能残留的主线程连接，再切换到临时库
    db.close_db()
    monkeypatch.setattr(db, "DB_PATH", str(tmp_path / "test.db"))
    monkeypatch.setattr(task_service, "TASK_LOGS_DIR", str(tmp_path / "task_logs"))
    db.init_db()
    yield str(tmp_path)
    db.close_db()


@pytest.fixture
def client(isolated_db):
    """FastAPI TestClient；不进入 lifespan，避免启动 scheduler 守护线程。"""
    from server.main import app
    from fastapi.testclient import TestClient

    c = TestClient(app)
    yield c
    try:
        c.close()
    except Exception:
        pass


@pytest.fixture
def profile(isolated_db):
    """插入一个可用于长任务的 profile，返回其 key。"""
    from server.data import repository as repo

    key = "example"
    repo.upsert_profile(key, "测试画像", {
        "key": key,
        "queries": ["AI 工程师"],
        "cities": ["深圳"],
        "advantage": "测试用虚构信息",
    })
    return key


def poll_task(client, task_id, timeout=5.0, interval=0.02):
    """轮询 GET /api/tasks/{id} 直到终态，返回最终 JSON（断言不 404）。"""
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        r = client.get("/api/tasks/%s" % task_id)
        assert r.status_code == 200, "task %s 不可轮询: %s" % (task_id, r.text)
        last = r.json()
        if last.get("status") in _TERMINAL:
            return last
        time.sleep(interval)
    raise AssertionError("task %s 未在 %.1fs 内到达终态: %s" % (task_id, timeout, last))
