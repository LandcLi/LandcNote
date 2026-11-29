<#
.SYNOPSIS
    构建 LandcNote 桌面端（Tauri），统一走 MSVC 目标。

.DESCRIPTION
    为什么不用 `cargo build` 直接跑：
      1. 默认 toolchain 是 stable-x86_64-pc-windows-gnu，产物 ~205 MB（DWARF 调试信息
         嵌在 exe 里）。MSVC 目标产物 ~13 MB，符号放独立 pdb，且是 Tauri 官方支持路径
         （后续做安装包 / 代码签名 / MSIX 都要求 msvc）。
      2. MSVC 目标需要 cl.exe 与 link.exe 在 PATH 上。本机 reg.exe 被安全策略禁用，
         官方 vcvars64.bat 跑不通，必须用 tooling/msvc-env.ps1 手工构造环境。

.PARAMETER Release
    release 构建（opt-level="s" + lto，见 desktop/Cargo.toml 的 profile）。

.PARAMETER Gnu
    回退到 gnu 目标（不依赖 MSVC，但产物 16 倍大）。仅在其他环境没有 MSVC 时使用。

.PARAMETER Locked
    传 --locked 给 cargo：依赖版本必须与 Cargo.lock 完全一致。
    CI 里用（本机开发时缺省不加，加依赖忘了更新 lock 时仍有救）。

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File tooling\build-desktop.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File tooling\build-desktop.ps1 -Release
#>
param(
    [switch]$Release,
    [switch]$Gnu,
    [switch]$Locked
)

$ErrorActionPreference = 'Stop'

# 独立执行，不 dot-source，所以这里设 Stop 是安全的（见 msvc-env.ps1 的注释）
$repoRoot = Split-Path -Parent $PSScriptRoot

# 工具链统一落位在 Z:\software\conding\tools（见 .workbuddy/skills/local-toolchain）。
#
# 但只在它真的存在时才接管：CI 的 runner 上没有 Z 盘，rustup/cargo 由
# dtolnay/rust-toolchain 装在默认位置（%USERPROFILE%\.cargo）。写死会让 CI 上的
# cargo 指向一个空目录 —— 症状是「明明装了 Rust，脚本却说找不到 cargo」，
# 而报错信息永远不会提到 Z: 盘。
$toolchainHome = 'Z:\software\conding\tools'
# 用字符串拼、**不要**用 Join-Path：`Join-Path 'Z:\...' 'cargo\bin'` 在 Z 盘不存在时
# 自己就抛 DriveNotFoundException，Test-Path 根本没机会返回 false（CI 上实测到的）。
if (Test-Path "$toolchainHome\cargo\bin") {
    $env:RUSTUP_HOME = Join-Path $toolchainHome 'sdk\rustup'
    $env:CARGO_HOME = Join-Path $toolchainHome 'cargo'
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}

$buildProfile = if ($Release) { 'release' } else { 'debug' }
$cargoArgs = @('build')

if ($Gnu) {
    Write-Host '目标：x86_64-pc-windows-gnu（体积会大很多）' -ForegroundColor Yellow
    $toolchain = 'stable-x86_64-pc-windows-gnu'
    $targetTriple = $null
    $mingw = 'Z:\software\conding\tools\sdk\mingw64\bin'
    if (Test-Path $mingw) { $env:PATH = "$mingw;$env:PATH" }
} else {
    . (Join-Path $PSScriptRoot 'msvc-env.ps1')
    $toolchain = 'stable-x86_64-pc-windows-msvc'
    $targetTriple = 'x86_64-pc-windows-msvc'
    $cargoArgs += @('--target', $targetTriple)
}

if ($Release) { $cargoArgs += '--release' }
if ($Locked) { $cargoArgs += '--locked' }

Push-Location (Join-Path $repoRoot 'desktop')
try {
    Write-Host "构建：$toolchain $buildProfile" -ForegroundColor Cyan
    & cargo "+$toolchain" @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败，exit=$LASTEXITCODE" }

    $outDir = if ($targetTriple) {
        Join-Path $repoRoot "desktop\target\$targetTriple\$buildProfile"
    } else {
        Join-Path $repoRoot "desktop\target\$buildProfile"
    }
    $exe = Join-Path $outDir 'landc-note-desktop.exe'
    if (-not (Test-Path $exe)) { throw "构建成功但找不到产物：$exe" }

    $size = [math]::Round((Get-Item $exe).Length / 1MB, 1)
    Write-Host ''
    Write-Host "产物  $exe  ($size MB)" -ForegroundColor Green
    Write-Host '注意：GUI 启动未被自动化验证，需要手工双击确认窗口正常。' -ForegroundColor DarkGray
}
finally {
    Pop-Location
}
