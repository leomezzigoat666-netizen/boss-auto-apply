#!/usr/bin/env bash
# 一条命令启动（POSIX）：优先 uv，其次 py，最后 python3；均绑定 127.0.0.1:8765
set -e
cd "$(dirname "$0")"
if command -v uv >/dev/null 2>&1; then
  uv run python run.py "$@"
elif command -v py >/dev/null 2>&1; then
  py run.py "$@"
else
  python3 run.py "$@"
fi
