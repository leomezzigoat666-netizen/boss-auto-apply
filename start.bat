@echo off
REM 一条命令启动（Windows）：优先 uv，其次 py（规避 WindowsApps python stub），绑定 127.0.0.1:8765
cd /d "%~dp0"
where uv >nul 2>nul
if %errorlevel%==0 (
  uv run python run.py %*
  goto :eof
)
where py >nul 2>nul
if %errorlevel%==0 (
  py run.py %*
  goto :eof
)
python run.py %*
