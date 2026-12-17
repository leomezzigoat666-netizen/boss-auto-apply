# 发布构建脚本（Windows-only）
# 使用绝对路径 cargo（当前会话 PATH 未刷新）；release + strip 产出单 exe。
$ErrorActionPreference = 'Stop'
$Cargo = 'C:\Users\19523\.cargo\bin\cargo.exe'
$Root = Split-Path -Parent $PSScriptRoot
$Target = Join-Path $Root 'target\release'

Write-Host '== cargo build --release =='
Push-Location $Root
try {
    & $Cargo build --release -p desktop
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed: $LASTEXITCODE" }
} finally {
    Pop-Location
}

$Exe = Join-Path $Target 'AutoToBoss.exe'
if (-not (Test-Path $Exe)) { throw "expected exe not found: $Exe" }
$Size = (Get-Item $Exe).Length
Write-Host ("built: {0} ({1:N1} MB)" -f $Exe, ($Size / 1MB))
Write-Host 'Q-07: 体积/冷启动实测见 README；阈值草案 <=20MB / <=2s。'
