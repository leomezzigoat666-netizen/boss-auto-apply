"""集中管理路径、端口、DB 路径与常量。

硬红线：
- HOST 固定 127.0.0.1，禁止任何公网监听配置项。
- 不含任何硬编码真实个人信息、密钥或真实账号。
- 所有路径基于 PROJECT_ROOT 派生，不硬编码绝对路径。
"""
import os

# 项目根：server/config.py -> server/ -> 项目根
PROJECT_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

HOST = "127.0.0.1"
PORT = 8765
VERSION = "0.1.0.0"

DATA_DIR = os.path.join(PROJECT_ROOT, "server", "data")
DB_PATH = os.path.join(DATA_DIR, "workstation.db")
SCHEMA_PATH = os.path.join(DATA_DIR, "schema.sql")

REPORTS_DIR = os.path.join(PROJECT_ROOT, "reports")
PROFILES_DIR = os.path.join(PROJECT_ROOT, "profiles")
TASK_LOGS_DIR = os.path.join(REPORTS_DIR, "tasks")
STATIC_DIR = os.path.join(PROJECT_ROOT, "web", "dist")

API_PREFIX = "/api"

# 红线常量对齐 src（仅声明阈值，不重写去重/节流算法）
MAX_CONSECUTIVE_FAILS = 4   # 连续失败 >= 4 中止（对齐 run_all.cmd_drain）
SEARCH_THROTTLE_SEC = 0.5   # 搜索节流
APPLY_THROTTLE_SEC = 0.8    # 投递节流
USED_GREETINGS_KEEP = 500   # 话术保留最近 500 条

# 任务状态机合法流转
TASK_STATUSES = ("queued", "running", "succeeded", "failed", "cancelled")
JOB_STATUSES = ("pending", "done", "failed", "dropped")
# task.type 唯一权威枚举：以实际入队值为准（collect/drain/survey 来自 API+scheduler；
# resume_sync/projects_sync 在 CR-001 修复后入队）。resume_render 为同步接口不建 task，已移除。
# sched/sync 为文档误写值，已移除。任何新增 type 必须先改此处并同步 docs/前端/schema。
TASK_TYPES = ("collect", "drain", "survey", "resume_sync", "projects_sync")


def ensure_dirs():
    """确保运行期所需目录存在（登录态目录 _chrome_prof 由 cdp 管理，此处不创建）。"""
    for d in (DATA_DIR, REPORTS_DIR, TASK_LOGS_DIR):
        os.makedirs(d, exist_ok=True)
