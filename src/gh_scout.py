"""GitHub 项目侦察：按岗位族搜"作品型"仓库，打分并抽 README，产出可写进简历的素材。

用法：
  python gh_scout.py --family ai_app --top 12
输出：reports/gh_candidates_<family>.json

判据（避免拿到框架源码/awesome 清单）：
  - 星数 50~12000（太高多半是框架/教程）
  - 排除 awesome-/tutorial/book/interview/leetcode/roadmap/cheatsheet
  - README 必须能读出来，且包含运行/部署痕迹（pip/uv/docker/npm/启动命令）
  - 体量 100KB~80MB
"""
import argparse
import base64
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request

sys.path.insert(0, ".")
from cdp import ROOT

UA = {"User-Agent": "Mozilla/5.0", "Accept": "application/vnd.github+json"}
BAD_NAME = re.compile(r"awesome|tutorial|book|interview|leetcode|roadmap|cheatsheet|"
                      r"course|handbook|guide|template|boilerplate|example", re.I)
RUN_HINT = re.compile(r"pip install|uv sync|docker run|docker compose|npm install|pnpm|"
                      r"poetry install|make dev|python main\.py|uvicorn|streamlit run|"
                      r"make\b|idf\.py|platformio|cmake|cubeide|keil|openocd|flash", re.I)

FAMILY_QUERIES = {
    "ai_app": [
        "rag chatbot language:python stars:>200",
        "llm agent framework application language:python stars:>200",
        "document parser llm pdf language:python stars:>100",
        "knowledge base qa llm language:python stars:>100",
        "fastapi llm service language:python stars:>100",
    ],
    "backend": [
        "fastapi production service language:python stars:>200",
        "task queue worker redis language:python stars:>200",
    ],
    "embedded": [
        "stm32 firmware language:c stars:>500",
        "esp32 project language:c stars:>800",
        "freertos embedded language:c stars:>300",
        "embedded linux driver language:c stars:>300",
        "rtos c project stars:>400",
    ],
}


def api(url, timeout=25):
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


def search_repos(q, per_page=20):
    url = f"https://api.github.com/search/repositories?q={urllib.parse.quote(q)}&sort=stars&order=desc&per_page={per_page}"
    try:
        return api(url).get("items", [])
    except Exception as e:
        print(f"  [search-fail] {q}: {e}")
        return []


def get_readme(full_name):
    """优先 raw（走 ghproxy），失败回落到 readme API（base64）。"""
    for url in (f"https://ghproxy.net/https://raw.githubusercontent.com/{full_name}/HEAD/README.md",
                f"https://api.github.com/repos/{full_name}/readme"):
        try:
            req = urllib.request.Request(url, headers=UA)
            with urllib.request.urlopen(req, timeout=25) as r:
                raw = r.read()
            if url.endswith("/readme"):
                d = json.loads(raw.decode("utf-8"))
                return base64.b64decode(d["content"]).decode("utf-8", "replace")
            return raw.decode("utf-8", "replace")
        except Exception:
            continue
    return ""


def rough_score(repo):
    stars = repo.get("stargazers_count", 0)
    size = repo.get("size", 0)  # KB
    name = repo.get("full_name", "")
    desc = (repo.get("description") or "").lower()
    if BAD_NAME.search(name) or BAD_NAME.search(desc):
        return None, "name-blacklist"
    if stars < 50 or stars > 12000:
        return None, "stars"
    if not (100 <= size <= 80000):
        return None, "size"
    import math
    s = min(30.0, math.log10(max(stars, 10)) * 8)          # 星数：对数，最高 30
    s += 12 if 300 <= size <= 20000 else 8                  # 体量像"能跑起来的工程"
    if repo.get("topics"):
        s += 4
    if (repo.get("language") or "") in ("Python", "TypeScript", "Java", "Go",
                                        "C", "C++", "Assembly", "Rust"):
        s += 4
    return round(s, 1), "ok"


def enrich(repo, readme):
    """从 README 抽可核对的事实：技术栈、功能点、部署方式。"""
    text = readme or ""
    low = text.lower()
    stack = []
    for kw in ["python", "fastapi", "flask", "django", "langchain", "llamaindex", "openai",
               "redis", "postgres", "mysql", "sqlite", "milvus", "faiss", "chroma", "qdrant",
               "elasticsearch", "docker", "kubernetes", "celery", "websocket", "sse",
               "react", "next.js", "vue", "streamlit", "gradio", "pytorch", "ocr"]:
        if kw in low:
            stack.append(kw)
    bullets = []
    for line in text.splitlines():
        t = line.strip()
        if re.match(r"^[-*+]\s+\S", t) and 8 <= len(t) <= 90:
            bullets.append(t.lstrip("-*+ ").strip())
        if len(bullets) >= 12:
            break
    return {
        "stack": stack,
        "bullets": bullets,
        "has_run_hint": bool(RUN_HINT.search(text)),
        "readme_chars": len(text),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--family", default="ai_app")
    ap.add_argument("--top", type=int, default=12)
    ap.add_argument("--max-readme", type=int, default=14)
    args = ap.parse_args()

    queries = FAMILY_QUERIES.get(args.family, FAMILY_QUERIES["ai_app"])
    pool = {}
    for q in queries:
        items = search_repos(q)
        print(f"[search] {q}: {len(items)}")
        for it in items:
            pool[it["full_name"]] = it
        time.sleep(7)  # 未认证 search 限速 10 次/分钟

    ranked = []
    for full, repo in pool.items():
        s, why = rough_score(repo)
        if s is not None:
            ranked.append((s, repo))
    ranked.sort(key=lambda x: -x[0])
    print(f"[筛选] 候选池 {len(pool)} → 通过粗筛 {len(ranked)}")

    out = []
    for s, repo in ranked[: args.max_readme]:
        full = repo["full_name"]
        readme = get_readme(full)
        if len(readme) < 500:
            print(f"  [skip] {full} README 太短({len(readme)})")
            continue
        meta = enrich(repo, readme)
        if not meta["has_run_hint"]:
            print(f"  [skip] {full} README 无运行痕迹")
            continue
        score = s + (10 if meta["has_run_hint"] else 0) + min(8, len(meta["stack"]))
        out.append({
            "full_name": full,
            "stars": repo["stargazers_count"],
            "lang": repo.get("language"),
            "size_kb": repo.get("size"),
            "desc": repo.get("description"),
            "topics": repo.get("topics", []),
            "url": repo["html_url"],
            "score": round(score, 1),
            "meta": meta,
            "readme_head": readme[:1800],
        })
        print(f"  [{len(out)}] {full} ★{repo['stargazers_count']} score={score:.1f} "
              f"stack={','.join(meta['stack'][:6])}")
        time.sleep(1.0)

    out.sort(key=lambda x: -x["score"])
    out = out[: args.top]
    path = os.path.join(ROOT, "reports", f"gh_candidates_{args.family}.json")
    with open(path, "w", encoding="utf-8") as f:
        json.dump({"family": args.family, "queries": queries, "candidates": out}, f,
                  ensure_ascii=False, indent=1)
    print(f"\n{len(out)} 个候选 → {path}")


if __name__ == "__main__":
    main()
