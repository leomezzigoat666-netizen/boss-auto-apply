"""引擎适配层：server 侧唯一 import src 的文件，封装现有能力且不改其任何字节。

红线固化点（不可绕过）：
- CDP 单实例锁 CDP_LOCK：所有页面操作 with CDP_LOCK 串行化。
- 搜索节流 sleep(0.5)、投递节流 sleep(0.8)。
- 送达判据 ok = res.startswith("sent")。
- 去重键 job_key = (strip(company), re.sub(r"\\s+","",title))，复用 run_all.job_key 口径，本层不重定义。
- 登录态仅 _chrome_prof（由 src/cdp.py 管理），本层不读写该目录。

src/*.py 与 cdp.cjs 原样复用：仅通过 sys.path 注入 PROJECT_ROOT/src 后 import。
"""
import os
import sys
import time
import threading

from ..config import (
    PROJECT_ROOT,
    SEARCH_THROTTLE_SEC,
    APPLY_THROTTLE_SEC,
    MAX_CONSECUTIVE_FAILS,
)

# 注入 src 到 sys.path（幂等），供 boss/pipeline/cdp 导入
_SRC = os.path.join(PROJECT_ROOT, "src")
if _SRC not in sys.path:
    sys.path.insert(0, _SRC)

import boss  # noqa: E402  (必须在 sys.path 注入后)
import pipeline  # noqa: E402
import survey_jd  # noqa: E402
import render_resume as _render_resume  # noqa: E402
import resume_sync as _resume_sync  # noqa: E402
import resume_edit as _resume_edit  # noqa: E402
from cdp import B  # noqa: E402

# 模块级 CDP 单实例锁：调度器与 API 触发共用，串行化所有页面操作
CDP_LOCK = threading.Lock()

# 去重键口径：直接复用 src.run_all.job_key（不重新定义）
try:
    import run_all as _run_all
    job_key = _run_all.job_key
except Exception:  # pragma: no cover - 极端环境兜底，口径仍与 run_all 一致
    import re as _re

    def job_key(company, title):
        return (company or "").strip(), _re.sub(r"\s+", "", title or "")


class EngineFailure(Exception):
    """引擎侧失败，供 services 记录 task=failed + 日志，不抛出到 Web 层。"""


def new_browser():
    """按任务创建 B 实例；仅创建不操作页面，页面操作须在 CDP_LOCK 内。

    P2/CR-006：已删除原无锁 search_cards（潜在并发直连 CDP 入口）；
    所有页面搜索统一走持锁的 collect()/survey_samples()。
    """
    return B()


def keep_job(card, profile):
    """过滤口径完全委托 boss.keep，返回 (ok, why)。"""
    return boss.keep(card, profile)


def make_greeting(jd_text, profile, job_title=""):
    """话术委托 pipeline.make_greeting；去重词表由 src 维护。"""
    return pipeline.make_greeting(jd_text, profile, job_title)


# ---- JD 调研：复用 survey_jd 的词典与过滤口径 ----

def survey_hit(text, aliases):
    """委托 survey_jd.hit（词命中口径不变）。"""
    return survey_jd.hit(text, aliases)


def survey_skill_dict(family="ai_app"):
    embedded = ["embedded", "固件", "嵌入式"]
    return (survey_jd.SKILL_DICT_EMBEDDED if family in embedded else survey_jd.SKILL_DICT)


def survey_exclude(family="ai_app"):
    embedded = ["embedded", "固件", "嵌入式"]
    return (survey_jd.EXCLUDE_TITLE_EMBEDDED if family in embedded else survey_jd.EXCLUDE_TITLE)


def survey_samples(family, keywords=None, limit=25, cities=None):
    """按 survey_jd.main 的过滤口径采集 JD 样本（不写文件），返回样本 dict 列表。"""
    import re as _re
    fam = getattr(survey_jd, "FAMILIES", {}).get(family, {})
    kws = keywords or fam.get("keywords", [])
    cities = cities or ["深圳", "广州"]
    excl = survey_exclude(family)
    seen, jobs = set(), []
    with CDP_LOCK:
        b = _ensure_browser()
        for city in cities:
            code = boss.CITY_CODES.get(city, boss.CITY_CODE)
            for kw in kws:
                cards = boss.search(b, kw, code, 1)
                for j in cards:
                    if not any(j.area.replace("·", "").startswith(c) for c in cities):
                        continue
                    if not _re.search(r"实习|实训|intern", j.title, _re.I):
                        continue
                    if any(w in j.title for w in excl):
                        continue
                    if j.url in seen:
                        continue
                    seen.add(j.url)
                    jobs.append(j)
                if len(jobs) >= int(limit) * 2:
                    break
            if len(jobs) >= int(limit) * 2:
                break
        samples = []
        for j in jobs:
            if len(samples) >= int(limit):
                break
            try:
                boss.open_job(b, j)
            except Exception:
                continue
            if not getattr(j, "jd", "") or len(j.jd) < 40:
                continue
            samples.append({"title": j.title, "company": j.company, "url": j.url,
                            "area": j.area, "jd": j.jd})
    return samples


# ---- 简历：委托 src 的 render/sync/edit（真实副作用在 CDP_LOCK 内串行） ----

def render_resume(profile_path, out_pdf):
    """生成 PDF（委托 render_resume.render，行为不变）。"""
    return _render_resume.render(profile_path, out_pdf)


def load_profile(key):
    import json
    path = os.path.join(PROJECT_ROOT, "profiles", "%s.json" % (key or "example"))
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def resume_sync(profile):
    """在线同步个人优势/技能/项目：真实副作用，须持锁，且调用方已 confirm。"""
    with CDP_LOCK:
        b = _ensure_browser()
        log = _resume_sync.sync_profile(b, profile)
        try:
            from ..config import REPORTS_DIR
            pdf = os.path.join(REPORTS_DIR, "resume_%s.pdf" % profile.get("key", "example"))
            name = "%s.pdf" % profile.get("key", "resume")
            if os.path.exists(pdf):
                log["attachment"] = _resume_sync.ensure_attachment(b, pdf, name)
        except Exception:
            pass
        return log


def resume_sync_projects(profile, only=None):
    """在线项目编辑：真实副作用，须持锁，且调用方已 confirm。"""
    with CDP_LOCK:
        b = _ensure_browser()
        return _resume_edit.sync_projects(b, profile, only)



# 进程内共享 B 实例（在锁内复用，避免重复启动 CDP 会话）
_BROWSER = None


def _ensure_browser():
    global _BROWSER
    if _BROWSER is None:
        _BROWSER = B()
    return _BROWSER


def collect(keywords, cities, pages, profile, repo):
    """收集：城市×关键词×页，boss.search/keep 过滤，job_key 去重后 upsert(pending)。

    每次成功搜索 time.sleep(0.5)（搜索节流红线）；未知城市跳过；边搜边存。
    返回新增条数。
    """
    added = 0
    known = set(job_key(j["company"], j["title"]) for j in repo.list_jobs(profile.get("key", ""), limit=100))
    done = repo.get_done_keys(profile.get("key", ""))
    with CDP_LOCK:
        b = _ensure_browser()
        for city in cities or ["深圳"]:
            code = boss.CITY_CODES.get(city)
            if not code:
                continue  # 未知城市跳过（对齐 run_all.cmd_collect）
            for kw in keywords or []:
                for page in range(1, int(pages) + 1):
                    try:
                        cards = boss.search(b, kw, code, page)
                    except Exception as e:
                        raise EngineFailure("search failed %s/%s/p%s: %s" % (city, kw, page, e))
                    if not cards:
                        break
                    time.sleep(SEARCH_THROTTLE_SEC)  # 红线：搜索节流 0.5s
                    for j in cards:
                        ok, _why = boss.keep(j, profile)
                        if not ok:
                            continue
                        k = job_key(j.company, j.title)
                        if k in known or k in done:
                            continue
                        known.add(k)
                        repo.upsert_job(
                            profile.get("key", ""), j.company, j.title,
                            area=getattr(j, "area", ""), url=getattr(j, "url", ""), city=city,
                            status="pending",
                        )
                        added += 1
    return added


def apply_one(job, profile, dry):
    """单条投递：直接委托 boss.apply_one（行为/选择器/话术原样），调用方持锁。

    ok = res.startswith("sent")（送达判据红线）。dry-run 不操作真机。
    返回 (ok, res)。
    """
    with CDP_LOCK:
        b = _ensure_browser()
        try:
            res = boss.apply_one(b, job, profile, dry=bool(dry))
        except Exception as e:
            res = "error:%s:%s" % (type(e).__name__, str(e))
        ok = res.startswith("sent")
        return ok, res


def apply_with_status(job, profile, dry, repo):
    """单条投递 + 状态落库。非 dry 且 ok 时同事务写 records+jobs=done；失败写 failed+dropped。

    dry-run 不计成功也不计失败。投递节流 sleep(0.8)（红线）。
    """
    ok, res = apply_one(job, profile, dry)
    if not dry:
        repo.write_record_with_job_status(
            profile_key=profile.get("key", ""),
            title=getattr(job, "title", ""),
            card_title=getattr(job, "title", ""),
            company=getattr(job, "company", ""),
            url=getattr(job, "url", ""),
            ok=ok,
            result=res,
            job_id=getattr(job, "id", None),
        )
    # dry-run：不写 records、不改 jobs.status、不计成功也不计失败，仅返回预览结果
    time.sleep(APPLY_THROTTLE_SEC)  # 红线：投递节流 0.8s
    return ok, res


def drain(profile, limit, dry, job_ids, repo):
    """投递主循环：取 pending 且非 done 条目，按 limit 截断。

    连续失败计数 >= 4 立即 break（4 次中止红线）；dry-run 不计成功也不计失败；
    返回 {sent, failed, aborted, items} 汇总。
    """
    done = repo.get_done_keys(profile.get("key", ""))
    pool = repo.pending_jobs(profile.get("key", ""), done, limit)
    if job_ids:
        wanted = set(job_ids)
        pool = [j for j in pool if j["id"] in wanted]

    sent = failed = 0
    aborted = False
    items = []
    for row in pool:
        if sent >= int(limit):
            break
        job = boss.Job(
            id=row["id"], title=row["title"], href="", url=row["url"],
            company=row["company"], area=row.get("area", ""), tags=[],
        )
        ok, res = apply_with_status(job, profile, dry, repo)
        items.append({"id": row["id"], "title": row["title"], "company": row["company"],
                      "ok": ok, "result": res, "dry": bool(dry)})
        if dry:
            continue  # dry-run 不计成功也不计失败
        if ok:
            sent += 1
            failed = 0
        else:
            failed += 1
            if failed >= MAX_CONSECUTIVE_FAILS:  # 红线：连续 4 次失败中止
                aborted = True
                break
    return {"sent": sent, "failed": failed, "aborted": aborted, "items": items}
