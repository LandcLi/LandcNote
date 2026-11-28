<#
.SYNOPSIS
    Android 模拟器加速诊断与修复。

.DESCRIPTION
    本机是 Proxmox VE(KVM) 上的 Windows 虚拟机，模拟器能否加速取决于三层：
      1) 宿主 Proxmox 是否开启嵌套虚拟化（CPU type=host + kvm_intel nested=1）
      2) Windows 里 VT-x/EPT 是否可见（VirtualizationFirmwareEnabled / SLAT）
      3) 加速后端是否就绪（AEHD 驱动 或 WHPX 平台功能）

    两条后端互斥：
      AEHD  —— 轻量内核驱动，不装 Hyper-V，装完立即生效，不需要重启
      WHPX  —— 微软 Hypervisor Platform API，需启用系统功能并重启，
               相当于在 KVM 里再套一层 Hyper-V，性能损失更大

    默认建议先试 AEHD；AEHD 因 hypervisor 已存在而拒绝工作，再转 WHPX。

.EXAMPLE
    # 只诊断，不改任何东西（普通权限即可）
    powershell -NoProfile -ExecutionPolicy Bypass -File tooling\emulator-accel.ps1 -Check

.EXAMPLE
    # 安装 AEHD 驱动（会自动请求管理员）
    powershell -NoProfile -ExecutionPolicy Bypass -File tooling\emulator-accel.ps1 -InstallAEHD

.EXAMPLE
    # 启用 WHPX（会自动请求管理员，完成后需重启）
    powershell -NoProfile -ExecutionPolicy Bypass -File tooling\emulator-accel.ps1 -EnableWHPX
#>
[CmdletBinding()]
param(
    [switch]$Check,
    [switch]$InstallAEHD,
    [switch]$EnableWHPX,
    [string]$SdkRoot = 'Z:\software\conding\tools\sdk\android'
)

$ErrorActionPreference = 'Continue'

function Write-Head($t) {
    Write-Output ''
    Write-Output ('=' * 60)
    Write-Output "  $t"
    Write-Output ('=' * 60)
}

function Test-Admin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal($id)).IsInRole([Security.Principal.WindowsBuiltinRole]::Administrator)
}

function Invoke-Elevated([string]$extraArgs) {
    # 自提权：把当前脚本原样用管理员再跑一遍，用户会看到一次 UAC。
    # 输出同时写日志，因为提权后的窗口独立，主进程拿不到它的 stdout。
    $log = Join-Path $env:TEMP 'aehd-install.log'
    Remove-Item $log -Force -ErrorAction SilentlyContinue
    $inner = "& '$PSCommandPath' $extraArgs *>&1 | Tee-Object -FilePath '$log'"
    Write-Output '需要管理员权限，正在请求提升……（请在 UAC 弹窗点「是」）'
    Start-Process -FilePath 'powershell.exe' `
        -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-NoExit', '-Command', $inner) `
        -Verb RunAs
    Write-Output "已在新窗口以管理员身份执行。日志：$log"
    Write-Output '若没有看到 UAC 弹窗，说明它被系统策略自动取消了，需手动用管理员开 PowerShell 跑：'
    Write-Output "  $PSCommandPath -InstallAEHD"
}

function Get-AccelState {
    $exe = Join-Path $SdkRoot 'emulator\emulator.exe'
    if (-not (Test-Path $exe)) { return '(emulator.exe 不存在)' }
    $out = & $exe -accel-check 2>&1 | Out-String
    return $out.Trim()
}

# ---------------------------------------------------------------- 诊断
function Invoke-Diag {
    Write-Head '一、硬件与虚拟化'
    $cs = Get-CimInstance Win32_ComputerSystem
    $cpu = Get-CimInstance Win32_Processor
    Write-Output "CPU              : $($cpu.Name)"
    Write-Output "厂商 / 型号      : $($cs.Manufacturer) / $($cs.Model)"
    Write-Output "BIOS             : $((Get-CimInstance Win32_BIOS).Manufacturer)"
    Write-Output "VT-x 可见        : $($cpu.VirtualizationFirmwareEnabled)"
    Write-Output "SLAT(EPT) 可见   : $($cpu.SecondLevelAddressTranslationExtensions)"
    Write-Output "HypervisorPresent: $($cs.HypervisorPresent)   <- KVM 会置位，AEHD 可能据此拒绝"

    Write-Head '二、系统加速功能'
    Get-CimInstance -ClassName Win32_OptionalFeature -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match 'HypervisorPlatform|VirtualMachinePlatform|Microsoft-Hyper-V-All' } |
        ForEach-Object {
            $s = switch ($_.InstallState) { 1 { 'Enabled' } 2 { 'Disabled' } 3 { 'Absent' } default { "?$($_.InstallState)" } }
            Write-Output ("  {0,-32} {1}" -f $_.Name, $s)
        }

    Write-Head '三、AEHD 驱动状态'
    $svc = Get-Service -Name aehd -ErrorAction SilentlyContinue
    if ($svc) {
        Write-Output "服务存在，状态: $($svc.Status)"
    } else {
        Write-Output '服务不存在（驱动未安装）'
    }
    $sys = Join-Path $env:WINDIR 'System32\drivers\aehd.sys'
    Write-Output "驱动文件 aehd.sys: $(Test-Path $sys)"
    $extras = Join-Path $SdkRoot 'extras\google\Android_Emulator_Hypervisor_Driver'
    Write-Output "SDK 安装目录存在  : $(Test-Path $extras)"

    Write-Head '四、模拟器自检（最权威的判据）'
    Write-Output (Get-AccelState)

    Write-Head '五、结论与建议'
    $accel = Get-AccelState
    if ($accel -match 'is installed and usable') {
        Write-Output '加速可用，直接启动 AVD 即可。'
    } elseif (-not $cpu.VirtualizationFirmwareEnabled) {
        Write-Output 'VT-x 未透传。需要在 Proxmox 宿主把该虚机 CPU type 改成 host，'
        Write-Output '并确认宿主加载了嵌套虚拟化（Intel: kvm_intel nested=1）。虚拟机内无法解决。'
    } else {
        Write-Output 'VT-x 已透传，但加速后端未就绪。两条路：'
        Write-Output '  1) -InstallAEHD  轻量驱动，装完即用，不重启'
        Write-Output '  2) -EnableWHPX   微软平台功能，需重启，性能损失更大'
        Write-Output '建议先试 1，不行再试 2。'
    }
}

# ---------------------------------------------------------------- AEHD
function Invoke-InstallAEHD {
    Write-Head '安装 AEHD 驱动'
    if (-not (Test-Admin)) { Invoke-Elevated '-InstallAEHD'; return }

    $extras = Join-Path $SdkRoot 'extras\google\Android_Emulator_Hypervisor_Driver'
    $sys = Join-Path $env:WINDIR 'System32\drivers\aehd.sys'

    if (-not (Test-Path (Join-Path $extras 'aehd.sys'))) {
        Write-Output "本地没有安装包，开始下载……"
        $zip = Join-Path $env:TEMP 'aehd-windows_v2.2.zip'
        $url = 'https://dl.google.com/android/repository/aehd-windows_v2.2.zip'
        try {
            Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing -TimeoutSec 120
            Write-Output "下载完成: $zip"
        } catch {
            Write-Output "下载失败: $($_.Exception.Message)"
            Write-Output '可改用 Android Studio 的 SDK Manager 再装一次「Android Emulator hypervisor driver」，'
            Write-Output '装完（哪怕报失败）安装包会留在上面那个目录里，再重跑本脚本。'
            return
        }
        New-Item -ItemType Directory -Force -Path $extras | Out-Null
        Expand-Archive -Path $zip -DestinationPath $extras -Force
        Write-Output "已解压到: $extras"
    }

    # 不走 silent_install.bat：它先靠 CScript 生成 vbs 自提权，UAC 被自动取消时
    # 会以普通权限继续往下跑，然后所有失败都归成一句「系统找不到指定的路径」，
    # 无法判断卡在哪一步。官方真正的安装动作只有一行：
    #   RUNDLL32.EXE SETUPAPI.DLL,InstallHinfSection DefaultInstall 132 .\aehd.Inf
    # 这里直接执行它，并逐项校验结果。
    $inf = Join-Path $extras 'aehd.Inf'
    if (-not (Test-Path $inf)) {
        Write-Output "找不到 $inf，安装包不完整。"
        return
    }

    Write-Output ''
    Write-Output '--- 1) 清理旧服务（若有）---'
    foreach ($svcName in @('gvm', 'aehd')) {
        $s = Get-Service -Name $svcName -ErrorAction SilentlyContinue
        if ($s) {
            Write-Output "  发现 $svcName，先停止并删除"
            & sc.exe stop $svcName 2>&1 | Out-Null
            & sc.exe delete $svcName 2>&1 | Out-Null
        }
    }
    Write-Output '  完成'

    Write-Output '--- 2) 通过 inf 安装驱动 ---'
    # 132 = 不弹重启提示；rundll32 不返回可靠错误码，靠后面的状态校验判定
    & rundll32.exe setupapi.dll,InstallHinfSection DefaultInstall 132 $inf
    Start-Sleep -Seconds 2

    Write-Output '--- 3) 校验驱动是否落地 ---'
    $sys = Join-Path $env:WINDIR 'System32\drivers\aehd.sys'
    Write-Output "  aehd.sys 存在: $(Test-Path $sys)"
    $svc = Get-Service -Name aehd -ErrorAction SilentlyContinue
    if ($svc) {
        Write-Output "  服务已创建: $($svc.Status)"
    } else {
        Write-Output '  服务未创建 —— inf 安装失败。常见原因：'
        Write-Output '    · 驱动签名验证未通过（Windows 需联网校验证书链）'
        Write-Output '    · 系统策略禁止内核驱动安装'
        Write-Output '    · 提权其实没成功（看窗口标题是否有「管理员」）'
        return
    }

    Write-Output '--- 4) 启动驱动 ---'
    $r2 = & sc.exe start aehd 2>&1 | Out-String
    Write-Output $r2.Trim()

    Write-Output '--- 5) 模拟器自检 ---'
    Write-Output (Get-AccelState)

    if ((Get-AccelState) -match 'is installed and usable') {
        Write-Output ''
        Write-Output '加速已就绪，直接启动模拟器即可。'
    } else {
        Write-Output ''
        Write-Output '驱动装上了但模拟器仍不可用，通常是这台 Windows 本身跑在 KVM 里、'
        Write-Output 'HypervisorPresent 已置位导致 AEHD 放弃。此时改用 -EnableWHPX。'
    }
}

# ---------------------------------------------------------------- WHPX
function Invoke-EnableWHPX {
    Write-Head '启用 WHPX（Windows Hypervisor Platform）'
    if (-not (Test-Admin)) { Invoke-Elevated '-EnableWHPX'; return }

    foreach ($f in @('HypervisorPlatform', 'VirtualMachinePlatform')) {
        $st = (Get-WindowsOptionalFeature -Online -FeatureName $f -ErrorAction SilentlyContinue).State
        Write-Output "$f 当前: $st"
        if ($st -ne 'Enabled') {
            Write-Output "  正在启用 $f ……"
            $r = Enable-WindowsOptionalFeature -Online -FeatureName $f -All -NoRestart -ErrorAction Continue
            Write-Output "  结果: RestartNeeded=$($r.RestartNeeded)"
        }
    }

    Write-Output ''
    Write-Output '需要重启才能真正生效。重启后执行：'
    Write-Output "  & '$SdkRoot\emulator\emulator.exe' -accel-check"
    Write-Output '看到 "WHPX ... is installed and usable" 即可。'
    Write-Output ''
    Write-Output '注意：WHPX 依赖 Windows 自带的 Hyper-V hypervisor，与 WSL2 / Docker Desktop 同类。'
    Write-Output '它跑在 Proxmox 的嵌套虚拟化之上，性能比 AEHD 差一截，但兼容性更好。'
}

# ---------------------------------------------------------------- 入口
if ($InstallAEHD) { Invoke-InstallAEHD; return }
if ($EnableWHPX) { Invoke-EnableWHPX; return }
Invoke-Diag
