# Developer-only UI walkthrough for ProxySwitch.
#
# Launches the debug build with an isolated data directory, drives the settings
# window through posted window messages on the app's own window handle, and
# records screenshots plus the saved config for review. It does not use the
# system mouse/keyboard and never tries to write the real proxy settings.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$exe = Join-Path $root 'target\debug\proxyswitch.exe'
$probe = Join-Path $root 'scripts\ui_probe.ps1'
$e2e = Join-Path $root 'target\e2e'
$data = Join-Path $e2e 'walkthrough-data'
$shots = Join-Path $e2e 'walkthrough'
$log = Join-Path $e2e 'walkthrough-probe.log'

if (Test-Path $data) { Remove-Item $data -Recurse -Force }
if (Test-Path $shots) { Remove-Item $shots -Recurse -Force }
New-Item -ItemType Directory -Force -Path $shots | Out-Null
Set-Content -Path $log -Value 'ProxySwitch UI walkthrough' -Encoding UTF8

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $exe
$psi.Arguments = '--settings'
$psi.UseShellExecute = $false
$psi.WorkingDirectory = $root
$psi.EnvironmentVariables['PROXYSWITCH_DATA_DIR'] = $data
$proc = [System.Diagnostics.Process]::Start($psi)
$script:appPid = $proc.Id

function Invoke-Probe {
    param(
        [string]$ProbeAction,
        [string]$Shot = '',
        [int]$AtX = 0,
        [int]$AtY = 0,
        [int]$Id = 0,
        [string]$Text = ''
    )
    $pargs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $probe, '-ProcessId', $script:appPid, '-Action', $ProbeAction)
    if ($Shot) { $pargs += @('-Out', $Shot) }
    if ($ProbeAction -in @('click', 'hit')) { $pargs += @('-X', "$AtX", '-Y', "$AtY") }
    if ($ProbeAction -eq 'settext') { $pargs += @('-ControlId', "$Id", '-Value', $Text) }
    $output = & powershell.exe @pargs 2>&1 | Out-String
    Add-Content -Path $log -Value ("[{0}] {1} -> {2}" -f $ProbeAction, $Shot, $output.Trim()) -Encoding UTF8
    return $output
}

function Snap([string]$name) {
    Invoke-Probe -ProbeAction snapshot -Shot (Join-Path $shots $name) | Out-Null
    Start-Sleep -Milliseconds 150
}

function ClickAt([int]$x, [int]$y) {
    Invoke-Probe -ProbeAction click -AtX $x -AtY $y | Out-Null
    Start-Sleep -Milliseconds 350
}

function SetField([int]$controlId, [string]$value) {
    Invoke-Probe -ProbeAction settext -Id $controlId -Text $value | Out-Null
    Start-Sleep -Milliseconds 250
}

try {
    $ready = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 150
        $proc.Refresh()
        if ($proc.HasExited) { throw "ProxySwitch exited early with code $($proc.ExitCode)" }
        if ($proc.MainWindowTitle -like 'ProxySwitch*') { $ready = $true; break }
    }
    if (-not $ready) { throw 'ProxySwitch settings window did not appear' }

    # Second launch with the same isolated environment must hand off to the
    # running instance instead of starting a second tray icon / window.
    $psi2 = New-Object System.Diagnostics.ProcessStartInfo
    $psi2.FileName = $exe
    $psi2.Arguments = '--settings'
    $psi2.UseShellExecute = $false
    $psi2.WorkingDirectory = $root
    $psi2.EnvironmentVariables['PROXYSWITCH_DATA_DIR'] = $data
    $second = [System.Diagnostics.Process]::Start($psi2)
    $second.WaitForExit(3000) | Out-Null
    Write-Output ("second_instance_exited={0} code={1}" -f $second.HasExited, $(if ($second.HasExited) { $second.ExitCode } else { 'n/a' }))
    if (-not $second.HasExited) { $second.Kill() }

    Snap '01-profiles-fresh.png'
    ClickAt 258 90
    Snap '02-wifi-empty.png'
    ClickAt 442 363                 # 使用当前 Wi‑Fi（受限环境下应给出温和提示）
    Snap '03-wifi-use-current.png'
    SetField 105 'Office-5G'
    ClickAt 858 363                 # ＋ 添加规则
    Snap '04-wifi-rule-added.png'
    ClickAt 894 645                 # 保存并应用
    Snap '05-wifi-saved.png'
    ClickAt 92 90                   # 代理配置标签
    Snap '06-profiles-rule-saved.png'
    SetField 101 'Office Proxy'
    SetField 102 'proxy.office.lan'
    SetField 103 '8080'
    Snap '07-profile-edited.png'
    ClickAt 894 645
    Snap '08-profile-saved.png'
    ClickAt 162 576                 # ＋ 新建配置
    Snap '09-new-profile.png'
    SetField 101 'Home Proxy'
    SetField 102 '192.168.1.2'
    SetField 103 '7891'
    ClickAt 894 645
    Snap '10-second-profile-saved.png'
    ClickAt 904 146                 # 删除（当前选中的第二个配置）
    Snap '11-profile-deleted-draft.png'
    ClickAt 894 645                 # 保存删除
    Snap '12-profile-delete-saved.png'
    SetField 103 '70000'
    Snap '13-invalid-port.png'
    ClickAt 894 645
    Snap '14-invalid-port-rejected.png'
    SetField 103 '8080'
    ClickAt 894 645
    Snap '15-port-fixed-saved.png'
    ClickAt 875 32                  # 顶栏系统代理开关（受限环境下应显示错误通知而非崩溃）
    Snap '16-toggle-denied-notice.png'

    if (Test-Path (Join-Path $data 'config.json')) {
        Copy-Item (Join-Path $data 'config.json') (Join-Path $e2e 'walkthrough-final-config.json') -Force
    } else {
        Write-Output 'config_not_written'
    }
    Invoke-Probe -ProbeAction list | Out-Null
    Invoke-Probe -ProbeAction exitapp | Out-Null
    Start-Sleep -Milliseconds 900
    $proc.Refresh()
    Write-Output ("graceful_exit={0}" -f $proc.HasExited)
} finally {
    $proc.Refresh()
    if (-not $proc.HasExited) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    }
}
Write-Output ("shots={0}" -f (Get-ChildItem $shots -Filter '*.png' | Measure-Object).Count)
