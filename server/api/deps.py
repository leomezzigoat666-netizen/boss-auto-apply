"""依赖注入与统一错误：get_db 连接管理、verify_confirm 危险操作二次校验。"""
from fastapi import HTTPException

from ..data.db import get_db, close_db


def db_dep():
    """FastAPI 依赖：yield 连接，请求结束关闭。"""
    conn = get_db()
    try:
        yield conn
    finally:
        close_db()


class _Codes:
    BAD_REQUEST = "ERR_BAD_REQUEST"
    CONFIRM_REQUIRED = "ERR_CONFIRM_REQUIRED"
    NOT_FOUND = "ERR_NOT_FOUND"
    ENGINE_FAILED = "ERR_ENGINE_FAILED"
    NOT_IMPLEMENTED = "ERR_NOT_IMPLEMENTED"
    VALIDATION = "ERR_VALIDATION"


CODES = _Codes()


def fail(status, detail, code=CODES.BAD_REQUEST):
    raise HTTPException(status_code=status, detail={"detail": detail, "code": code})


def verify_confirm(*, dry=True, confirm=False, require_confirm=False):
    """危险操作校验：dry=false 或 require_confirm 场景必须 confirm=true，否则 400。

    返回 None；不通过抛统一错误体 {detail, code}。
    """
    need = require_confirm or (not dry)
    if need and not confirm:
        fail(400, "危险操作需要 confirm=true（真实投递/在线简历同步）", CODES.CONFIRM_REQUIRED)


def not_found(what="resource"):
    fail(404, "%s not found" % what, CODES.NOT_FOUND)
