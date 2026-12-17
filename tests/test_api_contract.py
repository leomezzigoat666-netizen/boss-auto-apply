"""API 契约冒烟：health / docs / openapi 路径 / 统一错误体 / 枚举 / SPA 回退。

沿用 developer 阶段的 TestClient 冒烟口径，固化为可重复运行的契约测试。
"""
from server.config import VERSION


def test_health(client):
    r = client.get("/api/health")
    assert r.status_code == 200
    assert r.json() == {"status": "ok", "version": VERSION}


def test_docs_and_openapi_paths(client):
    assert client.get("/docs").status_code == 200
    paths = client.get("/openapi.json").json()["paths"]
    assert len(paths) >= 20, "openapi 路径数不足: %d" % len(paths)


def test_unified_error_body_404(client):
    r = client.get("/api/tasks/definitely_not_exist")
    assert r.status_code == 404
    body = r.json()
    assert body["code"] == "ERR_NOT_FOUND"
    assert "detail" in body


def test_validation_returns_400_with_code(client, profile):
    """Pydantic 校验失败 → 400 + {detail, code}。"""
    r = client.post("/api/apply", json={"dry": True})  # 缺 profile
    assert r.status_code == 400
    assert r.json()["code"] == "ERR_VALIDATION"


def test_sse_stream_not_implemented(client, isolated_db):
    from server.data import repository as repo

    # 直接建 task 记录，避免 enqueue(run_inline=True) 触发真实 collect 引擎
    repo.create_task("t_sse", "collect", "p")
    r = client.get("/api/tasks/t_sse/stream")
    assert r.status_code == 501
    assert r.json()["code"] == "ERR_NOT_IMPLEMENTED"


def test_spa_fallback(client):
    """前端已构建时 SPA 回退返回 index.html；未构建时根路由返回 JSON。"""
    r = client.get("/some/spa/route")
    assert r.status_code in (200, 404)
    if r.status_code == 200:
        assert "<html" in r.text.lower() or "<!doctype" in r.text.lower()
