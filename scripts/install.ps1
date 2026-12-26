[CmdletBinding()]
param(
    [switch]$NoBuild,
    [switch]$DesktopShortcut,
    [switch]$StartWithWindows
)

# Installs ProxySwitch for the current user (no administrator rights needed):
#   %LOCALAPPDATA%\Programs\ProxySwitch\ProxySwitch.exe
#   Start Menu shortcut (+ optional Desktop / Startup shortcut)
#
# Run from a regular, non-restricted PowerShell window. Use -NoBuild to install
# the checked-in dist\ProxySwitch.exe without invoking Cargo.

$ErrorActionPreference = 'Stop'
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$parentDir = Split-Path -Parent $scriptDir
# Works both inside the source tree (scripts\install.ps1 + dist\ProxySwitch.exe)
# and from the release zip (install.ps1 + ProxySwitch.exe in the same folder).
if (Test-Path (Join-Path $scriptDir 'Cargo.toml')) {
    $root = $scriptDir
} elseif (Test-Path (Join-Path $parentDir 'Cargo.toml')) {
    $root = $parentDir
} else {
    $root = $scriptDir
}
$distExe = Join-Path $root 'dist\ProxySwitch.exe'

if (-not $NoBuild -and (Test-Path (Join-Path $root 'Cargo.toml'))) {
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        throw '找不到 cargo。请安装 Rust（https://rustup.rs），或使用 -NoBuild 安装 dist\ProxySwitch.exe。'
    }
    Write-Host '正在编译 release 版本…'
    Push-Location $root
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo build --release 失败。' }
    } finally {
        Pop-Location
    }
    $builtExe = Join-Path $root 'target\release\proxyswitch.exe'
    if (-not (Test-Path $builtExe)) { throw "没有找到编译产物：$builtExe" }
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $distExe) | Out-Null
    Copy-Item $builtExe $distExe -Force
}

if (-not (Test-Path $distExe) -and (Test-Path (Join-Path $root 'ProxySwitch.exe'))) {
    $distExe = Join-Path $root 'ProxySwitch.exe'
}
if (-not (Test-Path $distExe) -and (Test-Path (Join-Path $parentDir 'ProxySwitch.exe'))) {
    # Release zip layout: scripts\install.ps1 next to ..\ProxySwitch.exe.
    $distExe = Join-Path $parentDir 'ProxySwitch.exe'
}
if (-not (Test-Path $distExe)) {
    throw "没有找到 $distExe。请先运行 cargo build --release，或解压包含 ProxySwitch.exe 的发布包。"
}

$installDir = Join-Path $env:LOCALAPPDATA 'Programs\ProxySwitch'
$target = Join-Path $installDir 'ProxySwitch.exe'
New-Item -ItemType Directory -Force -Path $installDir | Out-Null

# Stop an installed instance so the executable can be replaced. A clean exit
# would disable its proxy; force-stop here and let the next launch reconcile.
Get-Process -Name 'ProxySwitch' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500

Copy-Item $distExe $target -Force
Unblock-File -Path $target -ErrorAction SilentlyContinue

$shell = New-Object -ComObject WScript.Shell
function New-Shortcut([string]$linkPath, [string]$description) {
    $shortcut = $shell.CreateShortcut($linkPath)
    $shortcut.TargetPath = $target
    $shortcut.WorkingDirectory = $installDir
    $shortcut.IconLocation = "$target,0"
    $shortcut.Description = $description
    $shortcut.Save()
}

$programs = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
New-Item -ItemType Directory -Force -Path $programs | Out-Null
$startLink = Join-Path $programs 'ProxySwitch.lnk'
New-Shortcut $startLink 'ProxySwitch - Wi-Fi 感知的系统代理切换器'

if ($DesktopShortcut) {
    $desktop = [Environment]::GetFolderPath('Desktop')
    New-Shortcut (Join-Path $desktop 'ProxySwitch.lnk') 'ProxySwitch - Wi-Fi 感知的系统代理切换器'
}
if ($StartWithWindows) {
    $startup = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Startup'
    New-Shortcut (Join-Path $startup 'ProxySwitch.lnk') 'ProxySwitch - Wi-Fi 感知的系统代理切换器'
}

Write-Host ''
Write-Host "ProxySwitch 已安装到：$target"
Write-Host "开始菜单快捷方式：$startLink"
if ($DesktopShortcut) { Write-Host '已创建桌面快捷方式。' }
if ($StartWithWindows) { Write-Host '已添加开机启动快捷方式。' }
Write-Host ''
Write-Host '现在可以从开始菜单启动 ProxySwitch。首次运行会打开配置窗口；之后只显示托盘图标。'
Write-Host '配置数据位于：%APPDATA%\ProxySwitch'
