# 构造 MSVC 编译环境（等价于 vcvars64.bat）
#
# 为什么不用官方的 vcvars64.bat：
#   本机安全策略禁用了 reg.exe，而 vcvars64.bat 内部的 vsdevcmd 靠 reg.exe 查
#   VS 安装路径与 SDK 位置，一调用就失败。所以这里直接用 vswhere.exe 探测
#   （vswhere 是 VS Installer 自带的独立 exe，不依赖注册表查询），再手工拼出
#   PATH / INCLUDE / LIB 这三个变量。效果与 vcvars64.bat 等价。
#
# 用法（必须 dot-source，否则变量出不了作用域）：
#   . Z:\software\conding\project\repos\LandcNote\tooling\msvc-env.ps1
#   cargo +stable-x86_64-pc-windows-msvc build
#
# 在 Git Bash 里无法直接用，需要经 PowerShell：
#   powershell -NoProfile -Command ". .\tooling\msvc-env.ps1; cargo +stable-x86_64-pc-windows-msvc build"

# 注意：**不要**在这里写 $ErrorActionPreference = 'Stop'。
# 本脚本靠 dot-source 使用，全局偏好会污染调用方作用域——一旦设成 Stop，
# 调用方跑 cargo/rustc 时它们往 stderr 写编译进度会被 PowerShell 当成终止错误，
# 构建在开工几秒后就被误判为失败。（已经踩过一次，别再踩。）

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path $vswhere)) {
    throw "找不到 vswhere.exe：$vswhere（Visual Studio Installer 未安装？）"
}

$vsPath = & $vswhere -products * -latest `
    -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
    -property installationPath

if (-not $vsPath) {
    throw "vswhere 未找到带 VC Tools 的 VS 实例。请确认已安装「使用 C++ 的桌面开发」工作负载。"
}

# 取 VC\Tools\MSVC 下版本号最大的目录
$msvcRoot = Join-Path $vsPath 'VC\Tools\MSVC'
$msvcVer = Get-ChildItem $msvcRoot -Directory |
    Sort-Object { [version]($_.Name) } -Descending |
    Select-Object -First 1
if (-not $msvcVer) { throw "在 $msvcRoot 下找不到 MSVC 工具集" }
$msvc = $msvcVer.FullName

# 取 Windows Kits\10\Include 下版本号最大的 SDK
$kitsRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10'
$sdkVer = Get-ChildItem (Join-Path $kitsRoot 'Include') -Directory |
    Where-Object { $_.Name -match '^10\.' } |
    Sort-Object { [version]$_.Name } -Descending |
    Select-Object -First 1
if (-not $sdkVer) { throw "找不到 Windows SDK（$kitsRoot\Include 为空）" }
$sdkv = $sdkVer.Name

$env:PATH = "$msvc\bin\Hostx64\x64;$kitsRoot\bin\$sdkv\x64;$env:PATH"
$env:INCLUDE = @(
    "$msvc\include"
    "$kitsRoot\Include\$sdkv\ucrt"
    "$kitsRoot\Include\$sdkv\um"
    "$kitsRoot\Include\$sdkv\shared"
    "$kitsRoot\Include\$sdkv\winrt"
) -join ';'
$env:LIB = @(
    "$msvc\lib\x64"
    "$kitsRoot\Lib\$sdkv\ucrt\x64"
    "$kitsRoot\Lib\$sdkv\um\x64"
) -join ';'

# 供脚本或调试查看
$env:LAN_DC_MSVC_DIR = $msvc
$env:LAN_DC_SDK_VER = $sdkv

Write-Host "MSVC  $msvc" -ForegroundColor DarkGray
Write-Host "SDK   $sdkv" -ForegroundColor DarkGray

# 自检：确认 cl 和 link 真的可达
foreach ($tool in @('cl.exe', 'link.exe')) {
    $found = Get-Command $tool -ErrorAction SilentlyContinue
    if (-not $found) { throw "$tool 不在 PATH 中，环境构造失败" }
}
