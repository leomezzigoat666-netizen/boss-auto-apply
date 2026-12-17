"""简历服务：委托 render_resume / resume_sync / resume_edit。

真实副作用（在线同步、项目编辑）入口强制 confirm=true，默认不触发；
校验由 API 层 verify_confirm 完成，本层再次防御性检查。
"""
import os

from ..engine import adapter
from ..config import PROJECT_ROOT, REPORTS_DIR


class ConfirmRequired(Exception):
    pass


def _profile_path(key):
    return os.path.join(PROJECT_ROOT, "profiles", "%s.json" % key)


def render(profile_key):
    """生成 PDF，返回 {pdf_url, bytes, path}。无在线副作用。"""
    profile_path = _profile_path(profile_key)
    if not os.path.exists(profile_path):
        raise FileNotFoundError("profile not found: %s" % profile_key)
    out_pdf = os.path.join(REPORTS_DIR, "resume_%s.pdf" % profile_key)
    adapter.render_resume(profile_path, out_pdf)
    size = os.path.getsize(out_pdf) if os.path.exists(out_pdf) else 0
    return {"pdf_url": "/api/resume/file/%s" % profile_key, "bytes": size, "path": out_pdf}


def preview(profile_key):
    """预览地址：复用 render 生成的 html（render 保留 html）。"""
    out_pdf = os.path.join(REPORTS_DIR, "resume_%s.pdf" % profile_key)
    html = os.path.splitext(out_pdf)[0] + ".html"
    return {"preview_url": "/api/resume/file/%s?type=html" % profile_key if os.path.exists(html) else None}


def sync_profile(profile, confirm=False):
    """在线同步：真实副作用，必须 confirm=true。"""
    if not confirm:
        raise ConfirmRequired("在线简历同步需要 confirm=true")
    prof = adapter.load_profile(profile.get("key"))
    result = adapter.resume_sync(prof)
    return result


def sync_projects(profile, only=None, confirm=False):
    """项目编辑：真实副作用，必须 confirm=true。"""
    if not confirm:
        raise ConfirmRequired("项目编辑同步需要 confirm=true")
    prof = adapter.load_profile(profile.get("key"))
    return adapter.resume_sync_projects(prof, only)
