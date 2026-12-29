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
    # 正式入口：F:\_apps\costCraft（该目录存在时同步发布，避免只在项目树内更新）
    $pub = "F:\_apps\costCraft"
    if (Test-Path $pub) {
        Copy-Item "target\release\costCraft.exe" "$pub\costCraft.exe" -Force
        Write-Host "已发布到 $pub\costCraft.exe（正式入口）"
    } else {
        Write-Host "提示：$pub 不存在，未发布到正式入口"
    }
}
