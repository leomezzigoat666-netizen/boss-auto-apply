"""系统路由：健康检查。"""
from fastapi import APIRouter

from ...config import VERSION
from ..schemas import HealthOut

router = APIRouter(tags=["system"])


@router.get("/health", response_model=HealthOut)
def health():
    return {"status": "ok", "version": VERSION}
