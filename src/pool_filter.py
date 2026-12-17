"""按最新 profile 规则重新清洗池子（不重新搜索），把不符的标成 dropped。"""
import json
import os
import re
import sys

sys.path.insert(0, ".")
from cdp import ROOT
import boss

family = sys.argv[1] if len(sys.argv) > 1 else "ai_app"
pool_file = os.path.join(ROOT, "reports", f"pool_{family}.json")
profile = json.load(open(os.path.join(ROOT, "profiles", f"{family}.json"), encoding="utf-8"))
pool = json.load(open(pool_file, encoding="utf-8"))

dropped = []
for j in pool["jobs"]:
    if j["status"] != "pending":
        continue
    title = j["title"]
    reason = None
    # 这些是卡片标题层面的判断，与 boss.keep 的标题部分保持一致
    if any(w in title for w in boss.NON_TECH):
        reason = "non-tech"
    elif any(w in title for w in boss.BAD_TITLE):
        reason = "bad-title"
    elif any(w.lower() in title.lower() for w in profile.get("exclude", [])):
        reason = "off-family"
    elif not any(w.lower() in title.lower() for w in profile.get("include", [])):
        reason = "not-family"
    if reason:
        j["status"] = "dropped"
        j["drop_reason"] = reason
        dropped.append((title, j["company"], reason))

json.dump(pool, open(pool_file, "w", encoding="utf-8"), ensure_ascii=False, indent=1)

pending = [j for j in pool["jobs"] if j["status"] == "pending"]
print(f"剔除 {len(dropped)} 个，剩余待投 {len(pending)} 个：")
for t, c, r in dropped:
    print(f"  [drop:{r}] {t[:30]} | {c[:14]}")
print("\n--- 保留 ---")
for j in pending:
    print(f"  {j['city']} {j['title'][:34]} | {j['company'][:16]}")
