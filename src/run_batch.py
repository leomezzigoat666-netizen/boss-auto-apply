"""按岗位族批量投递：同一族岗位 → 同一套在线简历/附件/话术侧重。"""
import json
import os
import re
import sys
import time

from cdp import B, ROOT
import boss
import pipeline

RECORD = os.path.join(ROOT, "reports", "已投记录.json")


def load_record():
    try:
        with open(RECORD, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return []


def save_record(items):
    with open(RECORD, "w", encoding="utf-8") as f:
        json.dump(items, f, ensure_ascii=False, indent=1)


def job_key(company, title):
    """去重键：同一家公司 + 同一岗位标题 = 同一个 HR，别重复打招呼。
    同一职位可能被 Boss 拆成多个职位 ID（URL 不同），只按 URL 去重会重复。"""
    return (company or "").strip(), re.sub(r"\s+", "", title or "")


def run(profile_key="example", limit=8, dry=False, queries=None):
    profile = json.load(open(os.path.join(ROOT, "profiles", f"{profile_key}.json"), encoding="utf-8"))
    b = B()
    record = load_record()
    done_urls = {r.get("url") for r in record if r.get("ok")}
    done_keys = {job_key(r.get("company"), r.get("card_title") or r.get("title"))
                 for r in record if r.get("ok")}
    tried = set()
    tried_keys = set()

    jobs = []
    for kw in (queries or profile["queries"]):
        for page in (1, 2):
            cards = boss.search(b, kw, page=page)
            print(f"[搜索] {kw} p{page}: {len(cards)} 张卡片")
            if not cards:
                break
            for j in cards:
                ok, why = boss.keep(j, profile)
                if not ok:
                    continue
                k = job_key(j.company, j.title)
                if j.url in done_urls or k in done_keys:
                    continue
                if j.url in tried or k in tried_keys:
                    continue
                tried.add(j.url)
                tried_keys.add(k)
                jobs.append(j)
        if len(jobs) >= limit * 3:
            break

    print(f"[候选] {len(jobs)} 个（已过滤城市/非实习/非本族）")

    sent = 0
    fails = 0
    for j in jobs:
        if sent >= limit:
            break
        card_title = j.title
        try:
            res = boss.apply_one(b, j, profile, dry=dry)
        except Exception as e:
            res = f"error:{type(e).__name__}:{e}"
        ok = res.startswith("sent")
        # dry 只是预览：不计入成功，也不能算失败（否则连续 4 次就误触中止）
        good = ok or (dry and res.startswith("dry"))
        status = "OK " if ok else ("DRY" if res.startswith("dry") else "!! ")
        print(f"{status}{j.title[:26]} | {j.company[:12]} | {res[:90]}")
        record.append({
            "time": time.strftime("%Y-%m-%d %H:%M:%S"),
            "title": getattr(j, "title", ""),
            "card_title": card_title,
            "company": j.company,
            "url": j.url,
            "ok": ok,
            "result": res,
        })
        save_record(record)
        if good:
            sent += 1
            fails = 0
        else:
            fails += 1
            if fails >= 4:
                print("[中止] 连续 4 次失败，先停下来检查")
                break
        time.sleep(1.0)

    print(f"\n[完成] 本轮成功 {sent} 个")


if __name__ == "__main__":
    dry = "--dry" in sys.argv
    lim = 8
    fam = "example"
    for a in sys.argv:
        if a.startswith("--limit="):
            lim = int(a.split("=")[1])
        if a.startswith("--family="):
            fam = a.split("=")[1]
    run(profile_key=fam, limit=lim, dry=dry)
