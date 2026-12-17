"""把「一份简历能投的岗位」一次性穷尽：先收集成池子，再分批投递。

用法：
  python run_all.py --family=example --collect            # 多城市×多关键词，写入池子
  python run_all.py --family=example --drain --limit=12   # 从池子里投 12 个
  python run_all.py --family=example --status             # 看池子进度

池子文件：reports/pool_<family>.json；投递事实仍写 reports/已投记录.json（唯一真源）。
"""
import argparse
import json
import os
import re
import sys
import time

from cdp import B, ROOT
import boss

RECORD = os.path.join(ROOT, "reports", "已投记录.json")


def job_key(company, title):
    return (company or "").strip(), re.sub(r"\s+", "", title or "")


def load_record():
    try:
        with open(RECORD, encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return []


def save_record(items):
    with open(RECORD, "w", encoding="utf-8") as f:
        json.dump(items, f, ensure_ascii=False, indent=1)


def pool_path(family):
    return os.path.join(ROOT, "reports", f"pool_{family}.json")


def load_pool(family):
    try:
        with open(pool_path(family), encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return {"family": family, "jobs": []}


def save_pool(family, data):
    with open(pool_path(family), "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=1)


def done_keys():
    return {job_key(r.get("company"), r.get("card_title") or r.get("title"))
            for r in load_record() if r.get("ok")}


def cmd_collect(args):
    profile = json.load(open(os.path.join(ROOT, "profiles", f"{args.family}.json"), encoding="utf-8"))
    cities = profile.get("cities") or ["深圳"]
    b = B()
    pool = load_pool(args.family)
    known = {job_key(j["company"], j["title"]) for j in pool["jobs"]}
    done = done_keys()
    added = 0

    for city in cities:
        code = boss.CITY_CODES.get(city)
        if not code:
            print(f"[跳过] 未知城市 {city}")
            continue
        for kw in profile["queries"]:
            for page in range(1, args.pages + 1):
                try:
                    cards = boss.search(b, kw, code, page)
                except Exception as e:
                    print(f"  [搜索失败] {city}/{kw}/p{page}: {e}")
                    continue
                if not cards:
                    break
                time.sleep(0.5)  # 搜索节流，120 次连查别把账号搞进风控
                for j in cards:
                    ok, why = boss.keep(j, profile)
                    if not ok:
                        continue
                    k = job_key(j.company, j.title)
                    if k in known or k in done:
                        continue
                    known.add(k)
                    pool["jobs"].append({
                        "title": j.title, "company": j.company, "area": j.area,
                        "url": j.url, "city": city, "status": "pending",
                    })
                    added += 1
            print(f"[搜索] {city} {kw}: 池子 {len(pool['jobs'])}（新增 {added}）")
            save_pool(args.family, pool)  # 边搜边存，中断不丢

    save_pool(args.family, pool)
    pending = sum(1 for j in pool["jobs"] if j["status"] == "pending")
    print(f"\n收集完成：池子 {len(pool['jobs'])} 个，其中待投 {pending} 个 → {pool_path(args.family)}")


def cmd_drain(args):
    profile = json.load(open(os.path.join(ROOT, "profiles", f"{args.family}.json"), encoding="utf-8"))
    pool = load_pool(args.family)
    done = done_keys()
    b = B()
    record = load_record()

    todo = [j for j in pool["jobs"]
            if j["status"] == "pending" and job_key(j["company"], j["title"]) not in done]
    print(f"[待投] {len(todo)} 个，本轮上限 {args.limit}")

    sent = fails = 0
    for item in todo:
        if sent >= args.limit:
            break
        job = boss.Job(title=item["title"], href="", url=item["url"],
                       company=item["company"], area=item["area"], tags=[])
        try:
            res = boss.apply_one(b, job, profile)
        except Exception as e:
            res = f"error:{type(e).__name__}:{e}"
        ok = res.startswith("sent")
        print(("OK  " if ok else "!!  ") + f"{item['title'][:26]} | {item['company'][:12]} | {res[:80]}")

        item["status"] = "done" if ok else "failed"
        item["result"] = res[:200]
        record.append({
            "time": time.strftime("%Y-%m-%d %H:%M:%S"),
            "title": getattr(job, "title", item["title"]),
            "card_title": item["title"],
            "company": item["company"],
            "url": item["url"],
            "ok": ok,
            "result": res,
        })
        save_record(record)
        save_pool(args.family, pool)

        if ok:
            sent += 1
            fails = 0
        else:
            fails += 1
            if fails >= 4:
                print("[中止] 连续 4 次失败，先检查（登录态/发送按钮）")
                break
        time.sleep(0.8)

    pending = sum(1 for j in pool["jobs"] if j["status"] == "pending")
    print(f"\n本轮送达 {sent}；池子剩余待投 {pending}")


def cmd_status(args):
    pool = load_pool(args.family)
    jobs = pool["jobs"]
    stat = {}
    for j in jobs:
        stat[j["status"]] = stat.get(j["status"], 0) + 1
    print(f"池子 {len(jobs)} 个：{stat}")
    for j in jobs:
        if j["status"] == "pending":
            print("  待投", j["city"], j["area"], "|", j["title"][:30], "|", j["company"][:14])


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--family", default="example")
    ap.add_argument("--collect", action="store_true")
    ap.add_argument("--drain", action="store_true")
    ap.add_argument("--status", action="store_true")
    # Boss 新版搜索的 page 参数无效（拿回的仍是同一批，只是顺序变），默认只搜 1 页；扩量靠关键词
    ap.add_argument("--pages", type=int, default=1)
    ap.add_argument("--limit", type=int, default=12)
    a = ap.parse_args()
    if a.collect:
        cmd_collect(a)
    elif a.drain:
        cmd_drain(a)
    else:
        cmd_status(a)
