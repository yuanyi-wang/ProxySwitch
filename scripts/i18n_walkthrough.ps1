# Developer-only bilingual walkthrough. Uses posted window messages on the
# ProxySwitch settings window, keeps all data under target\e2e and never writes
# the real Windows proxy settings.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$exe = Join-Path $root 'target\debug\proxyswitch.exe'
$probe = Join-Path $root 'scripts\ui_probe.ps1'
$e2e = Join-Path $root 'target\e2e'
$data = Join-Path $e2e 'i18n-walkthrough-data'
$shots = Join-Path $e2e 'i18n-walkthrough'
$log = Join-Path $e2e 'i18n-walkthrough.log'

if (Test-Path $data) { Remove-Item $data -Recurse -Force }
if (Test-Path $shots) { Remove-Item $shots -Recurse -Force }
New-Item -ItemType Directory -Force -Path $shots | Out-Null
Set-Content -Path $log -Value 'ProxySwitch i18n walkthrough' -Encoding UTF8

function Start-App {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.Arguments = '--settings'
    $psi.UseShellExecute = $false
    $psi.WorkingDirectory = $root
    $psi.EnvironmentVariables['PROXYSWITCH_DATA_DIR'] = $data
    return [System.Diagnostics.Process]::Start($psi)
}

function Wait-Window($p) {
    for ($i = 0; $i -lt 45; $i++) {
        Start-Sleep -Milliseconds 150
        $p.Refresh()
        if ($p.HasExited) { throw "ProxySwitch exited early ($($p.ExitCode))" }
        if ($p.MainWindowTitle -like 'ProxySwitch *') { return }
    }
    throw 'Settings window did not appear'
}

function Invoke-Probe {
    param([string]$ProbeAction, [string]$Shot = '', [int]$AtX = 0, [int]$AtY = 0, [int]$Id = 0, [string]$Text = '')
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
    Start-Sleep -Milliseconds 180
}
function ClickAt([int]$x, [int]$y) {
    Invoke-Probe -ProbeAction click -AtX $x -AtY $y | Out-Null
    Start-Sleep -Milliseconds 400
}
function SetField([int]$id, [string]$value) {
    Invoke-Probe -ProbeAction settext -Id $id -Text $value | Out-Null
    Start-Sleep -Milliseconds 250
}
function Stop-App($p) {
    Invoke-Probe -ProbeAction exitapp | Out-Null
    for ($i = 0; $i -lt 25; $i++) {
        Start-Sleep -Milliseconds 120
        $p.Refresh()
        if ($p.HasExited) { return $true }
    }
    $p.Kill()
    return $false
}

$p = Start-App
$script:appPid = $p.Id
try {
    Wait-Window $p
    # Fresh installs follow the Windows display language. Force English on
    # machines whose UI language is Chinese so this walkthrough is repeatable.
    if ($p.MainWindowTitle -notlike '*Settings*') {
        ClickAt 743 32
    }
    Snap 'en-01-first-run-profiles.png'
    ClickAt 258 90
    Snap 'en-02-wifi-empty.png'
    ClickAt 442 363
    Snap 'en-03-wifi-use-current.png'
    SetField 105 'Office-5G'
    ClickAt 858 363
    Snap 'en-04-rule-added.png'
    ClickAt 894 645
    Snap 'en-05-rule-saved.png'
    ClickAt 92 90
    SetField 101 'Office Proxy'
    SetField 102 'proxy.office.lan'
    SetField 103 '8080'
    Snap 'en-06-profile-edited.png'
    ClickAt 894 645
    Snap 'en-07-profile-saved.png'
    SetField 103 '70000'
    Snap 'en-08-invalid-port.png'
    ClickAt 894 645
    Snap 'en-09-invalid-port-error.png'
    # Switch language while the editor is dirty: text fields and dirty state
    # must survive, and the choice must be saved immediately.
    ClickAt 676 32
    Snap 'zh-10-switched-while-dirty.png'
    Copy-Item (Join-Path $data 'config.json') (Join-Path $e2e 'i18n-config-after-zh-switch.json') -Force
    ClickAt 894 645
    Snap 'zh-10b-invalid-port-error.png'
    ClickAt 743 32
    Snap 'en-11-switched-back-dirty.png'
    ClickAt 894 645
    Snap 'en-12-port-error-again.png'
    SetField 103 '8080'
    ClickAt 894 645
    Snap 'en-13-port-fixed-saved.png'
    ClickAt 162 576
    Snap 'en-14-new-profile.png'
    SetField 101 'Office Proxy'
    ClickAt 894 645
    Snap 'en-15-duplicate-name-error.png'
    SetField 101 'Backup Proxy'
    SetField 102 '10.0.0.2'
    SetField 103 '7891'
    ClickAt 894 645
    Snap 'en-16-second-profile-saved.png'
    ClickAt 676 32
    Snap 'zh-17-second-profile.png'
    ClickAt 743 32
    $graceful = Stop-App $p
    Copy-Item (Join-Path $data 'config.json') (Join-Path $e2e 'i18n-final-config.json') -Force
    Write-Output "first_exit=$graceful config_language=$((Get-Content (Join-Path $data 'config.json') -Raw | ConvertFrom-Json).language)"

    # Restart against the saved config: English must persist and both profiles
    # plus the Wi-Fi rule must be reloaded.
    $p = Start-App
    $script:appPid = $p.Id
    Wait-Window $p
    Snap 'en-18-restarted.png'
    ClickAt 258 90
    Snap 'en-19-restarted-wifi.png'
    $graceful2 = Stop-App $p
    Write-Output "restart_exit=$graceful2 final_language=$((Get-Content (Join-Path $data 'config.json') -Raw | ConvertFrom-Json).language)"
} finally {
    if ($p -and -not $p.HasExited) { $p.Kill() }
}
