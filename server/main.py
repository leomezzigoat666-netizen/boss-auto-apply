"""FastAPI 应用：注册全部路由、挂载前端静态资源与 SPA 回退、启动/关闭钩子。

绑定地址固定 127.0.0.1（在 run.py 中配置），本文件不含任何公网监听配置。
"""
import os
from contextlib import asynccontextmanager

from fastapi import FastAPI, Request, HTTPException
from fastapi.responses import JSONResponse, FileResponse
from fastapi.exceptions import RequestValidationError
from fastapi.staticfiles import StaticFiles

from .config import PROJECT_ROOT, VERSION
from .data.db import init_db
from .data import migrate
from .api.routers import ROUTERS
from .api import deps
from .services import scheduler


@asynccontextmanager
async def lifespan(app: FastAPI):
    init_db()
    try:
        migrate.migrate_all()  # 一次性导入 JSON（幂等）
    except Exception:
        pass
    scheduler.start()
    yield
    scheduler.stop()


app = FastAPI(title="Boss 自动投递工作站", version=VERSION, lifespan=lifespan)

# 统一错误体：HTTPException detail 为 {detail, code} 时包装为 {detail, code}
@app.exception_handler(HTTPException)
async def http_exc(_request: Request, exc: HTTPException):
    # deps.fail 抛出 detail={"detail","code"}，直接作为顶层错误体返回（契约）
    if isinstance(exc.detail, dict) and "code" in exc.detail:
        return JSONResponse(status_code=exc.status_code, content=exc.detail)
    return JSONResponse(status_code=exc.status_code,
                        content={"detail": str(exc.detail), "code": deps.CODES.BAD_REQUEST})


@app.exception_handler(RequestValidationError)
async def validation_exc(_request: Request, exc: RequestValidationError):
    return JSONResponse(status_code=400,
                        content={"detail": "参数校验失败", "code": deps.CODES.VALIDATION})


@app.exception_handler(Exception)
async def unhandled(_request: Request, exc: Exception):
    # P2/CR-005：内部异常仅写服务端日志，响应统一泛化文案，避免泄漏路径/实现细节。
    import logging
    logging.getLogger("boss-workstation").exception("Unhandled error: %s", exc)
    return JSONResponse(status_code=500,
                        content={"detail": "服务器内部错误", "code": deps.CODES.ENGINE_FAILED})


for _r in ROUTERS:
    app.include_router(_r, prefix="/api")

# 前端静态资源挂载与 SPA 回退
_DIST = os.path.join(PROJECT_ROOT, "web", "dist")
if os.path.isdir(_DIST):
    @app.get("/{full_path:path}")
    async def spa(full_path: str):
        candidate = os.path.join(_DIST, full_path)
        if full_path and os.path.isfile(candidate):
            return FileResponse(candidate)
        index = os.path.join(_DIST, "index.html")
        if os.path.isfile(index):
            return FileResponse(index)
        return JSONResponse(status_code=404,
                            content={"detail": "frontend not built", "code": deps.CODES.NOT_FOUND})
else:
    @app.get("/")
    async def root():
        return {"name": "boss-workstation", "version": VERSION, "docs": "/docs"}
