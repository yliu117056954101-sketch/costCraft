# costCraft 构建脚本（项目专用）
# 用法：在项目根执行  scripts\build.ps1 [-Release]
# 说明：沙箱会话内 cargo 构建时 build script 探测清理会报「拒绝访问 os error 5」，
#       设 RUSTC_STAGE=1 绕开（沿用 weread 项目实测，见专家包 pitfalls 坑 1）。
param([switch]$Release)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)
$env:RUSTC_STAGE = "1"
if ($Release) { cargo build --release } else { cargo build }
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($Release) {
    New-Item -ItemType Directory -Force -Path "deliverables" | Out-Null
    Copy-Item "target\release\costCraft.exe" "deliverables\costCraft.exe" -Force
    Write-Host "已复制到 deliverables\costCraft.exe"
}
