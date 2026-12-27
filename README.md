# ProxySwitch

一个用 **Rust** 编写的轻量 Windows 托盘应用：单击托盘图标即可打开或关闭 Windows 手动系统代理，并可根据当前连接的 Wi‑Fi 自动使用不同的代理配置。

不需要管理员权限，不依赖 Electron 或 WebView2；界面与托盘使用原生 Win32 / GDI 绘制。正常情况下只调用 WLAN API 读取 Wi‑Fi；在系统限制 SSID 访问时才回退到 Windows 自带的 PowerShell。

![代理配置页面](docs/screenshot-profiles.png)

## 功能

- **托盘开关**：左键单击托盘图标，立即开启或关闭系统代理；右键菜单中也可以开关。
- **托盘菜单**：显示当前系统代理状态、当前使用的配置、当前 Wi‑Fi；可勾选“根据 Wi‑Fi 自动切换”；可打开设置或退出。
- **代理配置**：支持多个配置，每个配置包含名称、代理协议、主机、端口、绕过列表；可新建、复制、删除和设为默认。
- **代理协议**：
  - `HTTP + HTTPS`（推荐，同一个 HTTP 代理处理 HTTP 与 HTTPS）
  - 仅 `HTTP`
  - 仅 `HTTPS`
  - `SOCKS5`
- **Wi‑Fi 规则**：为指定 SSID 绑定一个代理配置；“使用当前 Wi‑Fi”可一键填入当前名称，也可以手动输入。未匹配任何规则或未连接 Wi‑Fi 时使用默认配置。
- **自动切换**：开启自动切换且系统代理已开启时，Wi‑Fi 变化后自动切换到匹配的配置（或默认配置），并立即应用到 Windows。
- **输入校验**：检查名称重复、主机格式、端口范围、SSID 长度和重复规则等；保存前实时预览最终写入注册表的 `ProxyServer` 值。
- **可靠状态管理**：首次开启时备份原来的 `ProxyServer` / `ProxyOverride`；关闭时恢复它们并设置 `ProxyEnable=0`。配置原子写入；损坏的配置会先备份再回到默认值。
- **单实例**：再次启动会唤醒已运行实例的设置窗口。
- **中英文界面**：设置窗口右上角提供 `中文 / English` 切换，点击后立即生效并保存；托盘菜单、通知、提示和校验错误都会随语言变化。
- **数字签名**：发布 exe 已做 Authenticode（SHA-256）签名并带 RFC 3161 时间戳；当前使用的是自签名开发证书，公开分发仍需正式代码签名证书，详见“数字签名”。

## 截图

| 中文 · 编辑代理配置 | English · Edit profile |
| --- | --- |
| ![中文界面：编辑办公室代理](docs/screenshot-office.png) | ![English UI: edit Office Proxy](docs/screenshot-office-en.png) |
| **中文 · Wi‑Fi 规则** | **English · Wi‑Fi rules** |
| ![中文界面：Wi‑Fi 规则](docs/screenshot-wifi.png) | ![English UI: Wi‑Fi rules](docs/screenshot-wifi-en.png) |

> 截图为隔离测试数据下的真实窗口渲染（测试环境位于低完整性沙箱，因此截图里显示“未连接 Wi‑Fi”）。

## 安全

- 漏洞报告方式、支持范围与安全设计说明见 [SECURITY.md](SECURITY.md)。
- 仓库已配置 CodeQL、Dependency Review、`cargo-deny` 依赖审计、OSSF
  Scorecard 与 Dependabot（见 `.github/workflows/`、`.github/dependabot.yml`、
  `deny.toml`）。
- 需要手动开启的 GitHub 仓库设置（Secret scanning、私密漏洞报告、分支规则等）
  见 [docs/github-security.md](docs/github-security.md)。
- 发布文件的签名验证方式见下文“数字签名”。

## 运行要求

- Windows 10 / 11，64 位（`x86_64-pc-windows-msvc`）
- 构建需要 Rust 1.85 或更新版本（使用 edition 2024），以及 MSVC 链接器和 Windows SDK（`rc.exe` 用于嵌入图标和清单）。
- 运行时不修改系统级设置，只需要当前用户的 `HKCU` 写入权限。

## 构建

```powershell
cargo test --lib
cargo build --release
```

产物是 `target\release\proxyswitch.exe`。构建脚本会嵌入应用图标、DPI 感知与通用控件 v6 清单（资源嵌入失败时会给出警告但仍生成可执行文件）。

## 安装与启动

把发布包解压到普通文件夹（例如 `C:\Tools\ProxySwitch`），或从普通 PowerShell 窗口运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\install.ps1 -NoBuild
```

发布压缩包同时带有根目录下的 `install.ps1` 和 `scripts\install.ps1`，解压后直接运行其中任意一个即可（发布包中不需要 `-NoBuild`）。

`install.ps1` 会把程序复制到 `%LOCALAPPDATA%\Programs\ProxySwitch` 并创建开始菜单快捷方式。可选参数：

- `-DesktopShortcut`：同时创建桌面快捷方式
- `-StartWithWindows`：同时创建开机启动快捷方式
- 在源码目录中不带 `-NoBuild`：先执行 `cargo build --release` 再安装（发布包目录中会直接使用自带的 `ProxySwitch.exe`）

首次运行会打开设置窗口；之后只显示托盘图标。也可以随时用下面的命令直接打开设置：

```powershell
.\ProxySwitch.exe --settings
```

如果托盘图标被 Windows 折叠，请点击任务栏右下角的 `^` 把它拖到任务栏上。

> **关于当前工作区的重要提示**：本次开发的工作区启用了 DSH 的低完整性文件标签，工作区内生成的可执行文件也会继承这个标签。Windows 会阻止低完整性进程写入当前用户的代理注册表设置，表现为“访问被拒绝”。因此**不要直接从当前工作区的 `dist` 或 `target` 里双击运行**；请从普通 PowerShell 窗口运行一次 `install.ps1 -NoBuild`（或把 exe 复制到桌面等普通文件夹后再运行）。安装到 `%LOCALAPPDATA%\Programs\ProxySwitch` 的副本具有正常完整性，可正常修改系统代理。这是开发沙箱的限制，不是普通文件夹中的程序行为。

## 使用说明

### 托盘

| 操作 | 效果 |
| --- | --- |
| 左键单击托盘图标 | 立即切换系统代理的开启 / 关闭 |
| 右键单击托盘图标 | 打开托盘菜单 |
| 菜单“代理配置…” | 打开设置窗口 |
| 菜单“退出 ProxySwitch” | 关闭由 ProxySwitch 开启的系统代理并退出 |

正常退出时会自动关闭系统代理并恢复启用前的 `ProxyServer` / `ProxyOverride`，避免把系统指向一个已经退出的本地代理。如果进程被强制结束，下次启动会根据保存的“期望开启状态”重新应用；把期望状态写为关闭，则清理残留。

### 界面语言

- 设置窗口右上角（电源开关左侧）有 `中文 | English` 切换按钮，点击后整个界面立即切换，无需重启。
- 首次运行（尚无配置文件）时跟随 Windows 显示语言：中文系统默认简体中文，其他语言系统默认英文；内置默认配置的名称也会使用对应语言。
- 语言选择会立即写入 `config.json` 的 `language` 字段（`"zh_cn"` 或 `"en"`），切换语言本身**不会**提交、清除或改动尚未保存的配置编辑。
- 已有旧版 `config.json` 没有 `language` 字段时按简体中文处理；手工写 `"zh-CN"`、`"zh"`、`"en-US"` 等别名也可以识别。
- 托盘菜单、通知气泡、确认对话框、配置校验错误和代理操作错误都读取同一份语言设置；在设置里切换后它们下一次显示时即为新语言。

实现上，`src/i18n/zh_cn.rs` 与 `src/i18n/en.rs` **各自是一个独立的语言文件**，只包含该语言的文本数据（`Strings` 的字段和对应协议文案）；`src/i18n/mod.rs` 负责语言枚举、按语言选择资源、`{name}` 形式占位符填充和少量公共查找函数。Rust 编译器会检查两个语言文件是否都填满了 `Strings` 的每个字段。新增第三种语言时：复制一个语言文件并翻译，在 `Language` 枚举与 `strings()` 的 `match` 中加一项，再把对应按钮接入界面即可。

### 配置匹配规则

1. 若“根据 Wi‑Fi 自动切换”**开启**：用当前 SSID 做**精确、区分大小写**的匹配；命中规则则使用规则绑定的配置，否则使用默认配置。
2. 若自动切换**关闭**：始终使用默认配置。
3. 当系统代理**已开启**且自动切换开启时，Wi‑Fi 变化会立即重新选择并应用配置；系统代理关闭时只更新当前 Wi‑Fi 显示，不会擅自打开代理。
4. 没有配置时不能开启系统代理；在设置里删除全部配置并保存会关闭系统代理。新增第一个配置时会自动将它设为默认配置。

### 系统代理与注册表

ProxySwitch 管理的位置是：

```text
HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings
```

写入的值：

| 协议 | `ProxyServer` 示例 |
| --- | --- |
| HTTP + HTTPS | `http=127.0.0.1:7890;https=127.0.0.1:7890` |
| 仅 HTTP | `http=127.0.0.1:7890` |
| 仅 HTTPS | `https=127.0.0.1:7890` |
| SOCKS5 | `socks=127.0.0.1:1080` |

同时写入 `ProxyEnable=1` 和 `ProxyOverride`（绕过列表），然后调用 `InternetSetOptionW(INTERNET_OPTION_SETTINGS_CHANGED)` 与 `INTERNET_OPTION_REFRESH` 通知 WinINet 刷新。

- 首次启用时，旧的 `ProxyServer`、`ProxyOverride` 会保存到 `proxy-backup.json`；后续切换配置不会覆盖这份原始备份。
- 关闭时先写 `ProxyEnable=0`，再恢复原始 `ProxyServer`、`ProxyOverride` 并删除备份。原本已开启的第三方代理**不会**被悄悄重新启用。
- **不会修改 `AutoConfigURL` / `AutoDetect`**。如果系统本来就启用了自动配置脚本（PAC）或“自动检测设置”，它们可能仍然生效或优先于手动代理，需要在 Windows“设置 → 网络和 Internet → 代理”中自行关闭。
- 绕过列表为空时删除 `ProxyOverride`；否则写入以分号分隔的列表，例如 `localhost;127.*;10.*;172.16.*;192.168.*;<local>`。
- 不支持代理用户名 / 密码：Windows 手动代理注册表项不提供可靠的凭据存储，需要认证的应用会自行弹出登录框或可能无法使用。

### 读取当前 Wi‑Fi 名称

1. **首选**：原生 WLAN API `WlanQueryInterface(wlan_intf_opcode_current_connection)`，直接读取已关联的 SSID；每 3 秒轮询一次。
2. **回退**：在 Windows 11 关闭“位置服务”等情况下，WLAN API 会返回 `ERROR_ACCESS_DENIED`。此时会改用 `Get-NetConnectionProfile`（过滤物理介质为 802.11 且状态为 Up 的适配器）读取网络连接配置名称；通常与 SSID 相同。
3. 回退查询在后台线程执行，不会因为启动 PowerShell 而卡住设置界面；完成一次查询后，约 2–3 个轮询周期（含查询耗时通常在 9–12 秒内）再刷新。启动时和点击“使用当前 Wi‑Fi”时会立即发起一次新查询并等待结果。

如果 Windows 不允许读取 Wi‑Fi 信息，设置窗口和托盘都会显示“未连接 Wi‑Fi”；仍可在 Wi‑Fi 规则页面手动输入 SSID（32 字节以内）。

### 数据文件

默认保存在 `%APPDATA%\ProxySwitch`（可用环境变量 `PROXYSWITCH_DATA_DIR` 覆盖，便于便携使用或隔离测试）：

| 文件 | 作用 |
| --- | --- |
| `config.json` | 界面语言（`language`）、代理配置、Wi‑Fi 规则、自动切换与期望的开关状态 |
| `proxy-backup.json` | 本次启用前的原始 `ProxyServer` / `ProxyOverride`；关闭后自动删除 |
| `proxyswitch.log` | 启动恢复、Wi‑Fi 变化、系统代理失败等诊断日志 |
| `config.json.invalid-*.bak` | 配置损坏或校验失败时的自动备份 |

`config.json` 先写入临时文件并 `fsync`，再原子替换；支持带 UTF-8 BOM 的手工编辑文件。

## 数字签名

发布包中的 `ProxySwitch.exe` 已使用 **Authenticode（SHA-256）** 签名，并带有 **RFC 3161 时间戳**：

| 项目 | 值 |
| --- | --- |
| 签名者主题 | `CN=ProxySwitch Development` |
| 证书 SHA-1 指纹 | `40733220F22BC436AC493E2C1211EEE1E159C1D7` |
| 证书有效期 | 2026-12-25 至 2029-12-25（本机时间） |
| 公钥证书文件 | `ProxySwitch-Development-CodeSigning.cer`（位于发布包根目录与 `dist`） |
| 时间戳 | DigiCert RFC 3161 SHA-256 时间戳 |

> **这是自签名开发证书，不是受公共 CA 信任的代码签名证书。** 发布用的 exe 已做密码学签名且带时间戳，签名在证书到期后仍可验证。发布流程本身不会修改任何机器的信任存储；在没有手动信任这张证书的 Windows 机器上，`Get-AuthenticodeSignature` 的状态会是 `UnknownError`（证书链终止于不受信任的根），SmartScreen/“未知发布者”提示也不会因为这次签名而消失。私钥不可导出，仅保存在当前用户的个人证书存储 `Cert:\CurrentUser\My` 中，没有放入仓库或发布包。

验证签名：

```powershell
Get-AuthenticodeSignature .\ProxySwitch.exe |
    Format-List Status, StatusMessage, SignerCertificate, TimeStamperCertificate
```

在未手动信任开发证书的机器上，应能看到 `SignerCertificate`（上面那张证书）、`TimeStamperCertificate`（DigiCert 时间戳）以及 `UntrustedRoot` 说明。若只在自己的机器上使用，可把 `.cer` 导入当前用户的“受信任的根证书颁发机构”和“受信任的发布者”；之后 `Status` 应变为 `Valid`，`signtool verify /pa` 也会通过。此操作只对当前 Windows 用户生效，请仅在受控的测试机上这样做；公开分发仍应使用 OV/EV 等公共可信代码签名证书重新签名。

### 在本机信任开发证书（可选，仅测试）

下面的 PowerShell 命令把发布包中的公钥证书加入**当前 Windows 用户**的信任存储，不需要管理员权限，也不会把私钥放到别处。其他 Windows 用户账号不受影响。

```powershell
$cer = '.\ProxySwitch-Development-CodeSigning.cer'
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\CurrentUser\Root
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\CurrentUser\TrustedPublisher
Get-AuthenticodeSignature .\ProxySwitch.exe | Format-List Status, SignerCertificate
```

如果希望**这台机器的所有用户**都信任，请用管理员 PowerShell 导入 `Cert:\LocalMachine\Root` 和 `Cert:\LocalMachine\TrustedPublisher`（需要 UAC 批准）。撤销当前用户信任、保留私钥证书的方法：

```powershell
$thumb = '40733220F22BC436AC493E2C1211EEE1E159C1D7'
Get-ChildItem Cert:\CurrentUser\Root, Cert:\CurrentUser\TrustedPublisher |
    Where-Object Thumbprint -eq $thumb |
    Remove-Item
```

> 把这张自签名开发证书加入根信任后，凡是用对应私钥签名的 exe 都会被当前用户视为受信任；请只在你的测试机或受控环境中这样做。它不会让你的软件在其他人的电脑上自动变成可信，也不等同于公共 CA 证书。

重新签名（需已安装 Windows SDK 的 `signtool.exe`）：

```powershell
# 开发自签名证书（不存在时会创建；不会加入任何信任存储）
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\sign.ps1 -SelfSigned -ExePath .\target\release\proxyswitch.exe

# 正式证书：PFX 密码从环境变量读取，不要写在命令行或聊天里
$secure = Read-Host 'PFX password' -AsSecureString
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
$env:PROXYSWITCH_PFX_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
[Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\sign.ps1 -PfxPath C:\secure\codesign.pfx -ExePath .\dist\ProxySwitch.exe

# 或使用当前用户证书存储中已有私钥的证书指纹
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\sign.ps1 -Thumbprint <SHA1> -ExePath .\dist\ProxySwitch.exe
```

`sign.ps1` 会先做 SHA-256 签名，再向 `http://timestamp.digicert.com` 请求 RFC 3161 时间戳；发布压缩包内也带有该脚本与公钥证书。注意：重新执行 `cargo build --release` 会覆盖目标 exe，因此签名必须在最终构建之后进行；修改并重新签名 exe 后，也应重新生成发布 zip。

## 已知限制

- 仅管理**手动系统代理**，不管理 PAC（自动配置脚本）或 WinHTTP 代理（`netsh winhttp`）。
- SOCKS5 依赖具体应用是否读取 Windows 的 `socks=` 设置；部分应用只使用 `http=`/`https=`。遇到这种情况可改用 HTTP + HTTPS 配置，或在应用内单独设置。
- 使用 Windows 网络隔离（循环回环豁免/AppContainer）的 UWP 应用不会使用系统代理。
- SSID 匹配为单个名称的精确匹配，不支持通配符、正则或 BSSID；不区分“同名不同 AP”。
- 仅对当前登录用户生效，不提供 Windows 服务或跨会话管理。
- ProxySwitch 不持续监视外部程序对 `ProxyEnable` 的修改；如果通过 Windows 设置或其他代理工具改了系统代理，托盘状态可能暂时不同步，切换一次即可重新应用。
- 不包含代码签名证书：首次运行可能触发 SmartScreen 提示；这属于未签名程序的常见情况。
- 路径中的主机名支持 IPv4、IPv6（自动加方括号）和常见域名；不解析需要认证的代理，也不做代理可用性探测（不验证上游代理是否在线）。
- 设置窗口使用固定布局、按系统 DPI 缩放；没有深色主题。当前只提供简体中文与英文两种界面语言。

## 测试与验证

```powershell
cargo test --lib
```

共 40 个单元测试（38 个默认执行，2 个默认忽略），覆盖配置解析与校验、主机规范化、协议到注册表字符串的映射、SSID 精确匹配、默认回退、删除后的引用修复、配置原子保存、损坏备份、BOM、后台 Wi‑Fi 结果收集，以及语言序列化、占位符替换、两种语言的核心文案和随语言变化的校验/代理错误等。

两个默认忽略的诊断 / 冒烟测试：

- `observed_wifi_reading_for_diagnostics`：读取本机当前 WLAN 状态与回退探测，不修改设置。
  `cargo test --lib observed_wifi_reading_for_diagnostics -- --ignored --nocapture`
- `real_registry_enable_switch_disable_smoke`：会短暂开启、切换协议并关闭当前用户的真实系统代理，结束时恢复原值。**只建议在普通 PowerShell 中手动运行**：
  `cargo test --lib proxy::tests::real_registry_enable_switch_disable_smoke -- --ignored --exact --nocapture`

本次交付中已经验证：

- 上述 38 个默认执行的单元测试全部通过（另有 2 个默认忽略的诊断/冒烟测试）。
- 真实代理冒烟测试在中等完整性环境中通过：写入 HKCU、WinINet 刷新、从 HTTP+HTTPS 切换到 SOCKS5、关闭并逐项恢复原注册表值。
- Wi‑Fi 探测在本机通过：WLAN API 因系统关闭位置服务返回 `ERROR_ACCESS_DENIED`，回退路径成功读到当前名称 `W11AJR1`。
- 隔离界面走查（`scripts/ui_walkthrough.ps1`）通过：首次启动、单实例、新建/编辑/删除配置、添加 Wi‑Fi 规则、保存/加载、端口校验、低权限下切换失败提示、无未保存更改时从托盘优雅退出。
- 双语界面走查（`scripts/i18n_walkthrough.ps1`）通过：首次启动跟随系统语言、`中文 | English` 即时切换、标题/字体/输入框占位提示同步切换、脏编辑在切换语言后保留、中文/英文校验提示、配置保存与重启后语言和配置加载。
- 受限沙箱中无法完成的验证：真实桌面上的托盘图标显示与鼠标菜单交互，以及真实 Wi‑Fi 切换后的自动切换。测试期间读取当前用户注册表的工具链运行在低完整性沙箱内，`Shell_NotifyIconW` 返回“访问被拒绝”，因此托盘交互和中等完整性桌面端到端流程需要在普通桌面会话中手动确认。

开发辅助脚本（不参与运行）：

- `scripts/generate_icon.py`：用 Pillow 重新生成 `assets/app.ico`。
- `scripts/ui_probe.ps1`、`scripts/ui_walkthrough.ps1`：仅用 `PrintWindow` 和发给 ProxySwitch 自身窗口的窗口消息做界面走查；不发送系统输入，也不修改真实代理设置。它们依赖 Windows PowerShell 5.1 和已编译的 debug 版本，输出在 `target\e2e`。
- `scripts/i18n_walkthrough.ps1`：双语走查脚本。覆盖语言即时切换、有未保存编辑时切换语言、中文/英文的表单校验、保存并在重启后加载；数据目录为 `target\e2e\i18n-walkthrough-data`。
- `scripts/sign.ps1`：用 `signtool.exe` 对 exe 做 SHA-256 Authenticode 签名和 RFC 3161 时间戳；支持 `-SelfSigned`、`-Thumbprint` 与 `-PfxPath` 三种证书来源。
- `scripts/install.ps1`：当前用户安装脚本。

## 项目结构

```text
src/
  main.rs       程序入口（Windows 子系统）
  app.rs        托盘、消息循环、Wi‑Fi 协调与配置应用
  ui.rs         原生 GDI 设置窗口
  proxy.rs      HKCU 代理设置、备份/恢复与 WinINet 刷新
  wifi.rs       WLAN API 与 PowerShell/网络配置回退
  config.rs     数据模型、解析、校验、匹配规则和相关单元测试
  store.rs      配置加载、原子保存与备份
  i18n/
    mod.rs      语言枚举、Strings 字段定义、模板填充与通用查找
    zh_cn.rs    简体中文全部用户可见文本
    en.rs       英文全部用户可见文本
assets/         应用图标（由 scripts/generate_icon.py 生成）
build.rs        图标/版本信息/清单资源嵌入
app.manifest    PerMonitorV2、UTF-8 活动代码页、通用控件 v6
scripts/        安装与开发辅助脚本
docs/           README 截图
```

## 许可证

MIT，见 [LICENSE](LICENSE)。
