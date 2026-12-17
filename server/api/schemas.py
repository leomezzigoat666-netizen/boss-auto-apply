"""Pydantic v2 请求/响应模型，与 tech-design §3.3.6 契约逐字段一致。

枚举全列：job.status / task.type / task.status / scheduler.type。
危险操作：dry 默认 true，confirm 默认 false。
"""
from typing import Any, Dict, List, Literal, Optional
from pydantic import BaseModel, Field

from ..config import JOB_STATUSES, TASK_STATUSES, TASK_TYPES

# task.type 唯一权威契约：Literal 固化 + 与 config.TASK_TYPES 启动时一致性断言（CR-003）
TaskType = Literal["collect", "drain", "survey", "resume_sync", "projects_sync"]
assert set(TaskType.__args__) == set(TASK_TYPES), "task.type 枚举与 config.TASK_TYPES 不一致"


class HealthOut(BaseModel):
    status: str
    version: str


class ErrorBody(BaseModel):
    detail: str
    code: str


# ---------- profiles ----------
class ProfileSummary(BaseModel):
    key: str
    label: str
    is_current: int = 0
    created_at: Optional[str] = None
    updated_at: Optional[str] = None


class ProfileCreate(BaseModel):
    key: str
    label: str = ""
    data: Dict[str, Any] = Field(default_factory=dict)


class ProfileOut(BaseModel):
    key: str
    label: str = ""
    data: Dict[str, Any] = Field(default_factory=dict)
    is_current: int = 0


# ---------- jobs ----------
class JobOut(BaseModel):
    id: int
    profile_key: str
    company: str
    title: str
    area: str = ""
    url: str = ""
    city: str = ""
    status: str
    result: str = ""
    drop_reason: str = ""


class JobStats(BaseModel):
    pending: int = 0
    done: int = 0
    failed: int = 0
    dropped: int = 0


class CollectRequest(BaseModel):
    profile: str
    cities: Optional[List[str]] = None
    queries: Optional[List[str]] = None
    pages: int = 1


class ApplyRequest(BaseModel):
    profile: str
    limit: int = 12
    dry: bool = True            # 默认 dry-run（红线）
    confirm: bool = False       # 真实投递须 confirm=true（红线）
    job_ids: Optional[List[int]] = None


# ---------- tasks ----------
class TaskOut(BaseModel):
    id: str
    type: TaskType
    profile_key: str = ""
    status: str
    progress: int = 0
    total: int = 0
    result: Any = None
    error: str = ""
    log_path: str = ""


class TaskCreated(BaseModel):
    task_id: str


# ---------- logs ----------
class LogEntry(BaseModel):
    line: str


# ---------- resume ----------
class ResumeRenderRequest(BaseModel):
    profile: str


class ResumeRenderOut(BaseModel):
    pdf_url: str
    bytes: int


class ResumeSyncRequest(BaseModel):
    profile: str
    confirm: bool = False


class ProjectsSyncRequest(BaseModel):
    profile: str
    only: Optional[List[str]] = None
    confirm: bool = False


# ---------- survey ----------
class SurveyRequest(BaseModel):
    family: str = "ai_app"
    profile: str = ""
    keywords: Optional[List[str]] = None
    limit: int = 25


class SkillStat(BaseModel):
    skill: str
    count: int
    rate: float


class SurveyOut(BaseModel):
    id: int
    profile_key: str = ""
    family: str
    sampled_at: str = ""
    sample_size: int = 0
    stats: List[SkillStat] = Field(default_factory=list)


# ---------- scheduler ----------
class SchedulerCreate(BaseModel):
    profile: str
    type: str                   # collect | drain（全列于 api-docs）
    interval: int = 300
    limit: int = 12
    enabled: bool = True


class SchedulerOut(BaseModel):
    id: str
    profile: str
    type: str
    interval: int
    limit: int
    enabled: bool
    last_run: float = 0
