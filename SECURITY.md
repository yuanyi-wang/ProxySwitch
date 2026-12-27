# Security Policy

## Supported versions

Security fixes are provided for the latest released minor line.

| Version | Supported |
| ------- | --------- |
| 0.2.x   | ✅        |
| 0.1.x   | ❌ (end of life) |

Only builds produced from a tagged release of this repository (or from a release
asset published here) are supported. Rebuilds made from modified sources are your
own responsibility.

## Reporting a vulnerability

**Please do not open a public issue for a security problem.**

Use GitHub's private vulnerability reporting:

1. Open <https://github.com/yuanyi-wang/ProxySwitch/security/advisories/new>
   (Security tab → Advisories → *Report a vulnerability*).
2. Include:
   - affected version (`ProxySwitch.exe` → Properties → Details, or the release tag);
   - Windows version and architecture;
   - steps to reproduce, the impact you expect, and a proof of concept if you have one;
   - relevant log lines from `%APPDATA%\ProxySwitch\proxyswitch.log`.

Please redact Wi‑Fi names (SSIDs), proxy hosts, and any credentials before
attaching files. The application never logs proxy passwords, because it does not
store any.

If GitHub private reporting is unavailable, open a normal issue that only asks
the maintainer for a private channel — without technical details.

## What to expect

These are best-effort targets, not a contractual SLA:

| Stage | Target |
| ----- | ------ |
| Acknowledgement | 3 business days |
| Initial assessment and severity | 7 calendar days |
| Fix for Critical / High | 7 / 14 days after assessment |
| Fix for Medium / Low | Next scheduled release |
| Public disclosure | By agreement, 90 days by default |

We will keep you informed if a fix takes longer, and we will credit reporters in
the advisory unless you ask to stay anonymous.

## Scope

In scope:

- proxy profile parsing and validation (`src/config.rs`);
- writes to `HKCU\...\Internet Settings` and backup/restore handling
  (`src/proxy.rs`);
- Wi‑Fi name detection, including the `Get-NetConnectionProfile` fallback
  (`src/wifi.rs`);
- configuration file handling, atomic save, and restore-from-backup
  (`src/store.rs`);
- the native settings window and tray code (`src/ui.rs`, `src/app.rs`);
- the PowerShell invocation used for the Wi‑Fi fallback;
- release packaging and signing scripts in `scripts/`.

Out of scope:

- anything that requires the attacker to already have administrator rights, write
  access to `%APPDATA%`, or the ability to run code as the user;
- Microsoft SmartScreen reputation, "unknown publisher" prompts, or the fact that
  the development build is self-signed (see *Signing* below);
- vulnerabilities in third-party proxy clients (Clash, v2rayN, …) that this tool
  merely points at;
- PAC/auto-config behaviour and apps that ignore the Windows manual proxy;
- missing features or hardening suggestions without a concrete attack (open a
  normal issue instead);
- social engineering and physical access.

## Security design notes

- **No telemetry or update checks.** ProxySwitch performs no outbound network
  requests at runtime. The only child process it starts is Windows PowerShell for
  the local `Get-NetConnectionProfile` fallback.
- **Least privilege.** It runs as the signed-in user, writes only under `HKCU`
  and `%APPDATA%\ProxySwitch`, and never requests elevation.
- **Proxy state is recoverable.** The pre-existing `ProxyServer` and
  `ProxyOverride` values are backed up to `proxy-backup.json` before the first
  enable and restored on disable; `AutoConfigURL` is never modified.
- **Config is validated before use.** Corrupt or invalid files are backed up
  (`.invalid-<timestamp>.bak`) and replaced with defaults instead of being trusted.
- **No secrets at rest.** The app does not store proxy credentials, and the
  development signing key is not exported to the repository or the release
  archive.
- **Dependency and code hygiene.** `Cargo.lock` is committed; CI runs CodeQL,
  `cargo-deny` (advisories, licenses, sources, bans), Dependency Review, and
  Dependabot updates. See `.github/workflows/` and `deny.toml`.

## Signing

Release executables are Authenticode-signed with SHA-256 and RFC 3161 timestamped.

The current certificate, `CN=ProxySwitch Development`, is a **self-signed
development certificate**. It is not trusted by Windows out of the box, so
downloads show an unknown publisher until you install the public certificate
yourself (see the README). Treat it as tamper-evidence, not as proof of identity:
anyone can create a certificate with the same subject name. Verify the SHA-1
thumbprint `40733220F22BC436AC493E2C1211EEE1E159C1D7` before trusting it.

Public releases are expected to be re-signed with a CA-issued certificate; when
that changes, this section and the README will be updated.

To verify a download:

```powershell
Get-AuthenticodeSignature .\ProxySwitch.exe | Format-List Status, SignerCertificate, TimeStamperCertificate
Get-FileHash .\ProxySwitch.exe -Algorithm SHA256
```

Compare the SHA-256 hash with the release notes.

## Safe harbour

We will not pursue legal action for research that:

- stays within the scope above;
- uses a test machine or test data, does not target other users, and does not
  degrade anyone's service;
- respects privacy and does not exfiltrate data beyond the minimum needed to
  demonstrate the issue;
- gives us a reasonable opportunity to fix the issue before disclosure.

---

## 中文说明

### 支持的版本

仅对 **0.2.x** 提供安全修复；**0.1.x 已停止支持**。只有本仓库标签构建的版本
或本仓库 Releases 中发布的二进制文件在支持范围内。

### 如何报告漏洞

**请不要在公开 Issue 中报告安全问题。** 请使用 GitHub 的私密漏洞报告：

<https://github.com/yuanyi-wang/ProxySwitch/security/advisories/new>

（仓库 Security 标签页 → Advisories → *Report a vulnerability*）

请在报告中提供：受影响的版本、Windows 版本与架构、复现步骤、预期影响和
POC；如有可能，附上 `%APPDATA%\ProxySwitch\proxyswitch.log` 中的相关日志。
提交前请隐去 Wi‑Fi 名称、代理地址和任何凭据。本程序不保存代理密码，因此
日志中也不会出现密码。

### 处理时限（尽力而为，不构成 SLA）

3 个工作日内确认，7 天内给出初步评估；严重/高危问题在评估后 7/14 天内修复，
中低危问题随下一个版本发布；默认协调披露周期为 90 天。

### 在范围内

代理配置解析与校验、注册表代理项写入与备份恢复、Wi‑Fi 名称读取及 PowerShell
回退、配置文件读写与损坏恢复、设置窗口与托盘代码、发布与签名脚本。

### 不在范围内

需要管理员权限或已能写入 `%APPDATA%` 才能利用的问题；SmartScreen 声誉与
自签名证书导致的“未知发布者”提示；第三方代理客户端自身的漏洞；PAC/自动
配置行为以及不读取 Windows 手动代理的应用；没有具体攻击场景的加固建议。

### 签名说明

当前发布使用自签名开发证书 `CN=ProxySwitch Development`，默认不被 Windows
信任，只能作为“文件是否被篡改”的辅助证据，不能作为发布者身份证明。信任前
请核对指纹 `40733220F22BC436AC493E2C1211EEE1E159C1D7`。公开分发时应改用
CA 签发的代码签名证书。

### 安全研究免责

对于遵守上述范围、仅在测试环境验证、不侵犯他人隐私、并在披露前给我们合理
修复时间的安全研究，我们不会采取法律行动。

