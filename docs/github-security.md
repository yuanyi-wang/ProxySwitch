# GitHub 安全设置清单

仓库内的文件已经就位（`SECURITY.md`、`deny.toml`、`.github/workflows/*`、
Dependabot 配置）。但有些安全能力**只能通过 GitHub 仓库设置开启**，无法由
仓库文件自动生效。本文按顺序列出需要手动完成的项目，以及可复制的 `gh` 命令。

先安装并登录 GitHub CLI：

```powershell
gh auth login
gh auth status
```

下文命令里的 `yuanyi-wang/ProxySwitch` 是本仓库地址。

## 一键应用（推荐）

仓库内提供了 `scripts/setup-github-security.ps1`，登录 `gh` 后可一次性应用
第 1–7 项中能通过 API 设置的项（Dependabot、私密漏洞报告、Secret scanning、
关闭 CodeQL 默认设置、Actions 默认只读权限），并可选创建分支规则集：

```powershell
gh auth login

# 只看将要执行的操作
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\setup-github-security.ps1 -DryRun

# 应用设置（不创建分支规则）
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\setup-github-security.ps1

# 同时创建 protect-main 规则集；等工作流至少成功运行一次后再加必需检查
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\setup-github-security.ps1 -ApplyRuleset
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\setup-github-security.ps1 -ApplyRuleset -RequireChecks
```

脚本是幂等的，重复执行只会重新应用相同设置；单步失败不会中断其余步骤，
请查看输出中的 `FAILED` 行。下面的手工步骤保留作为对照与排错参考。

---

## 1. 开启依赖告警与安全更新

界面：**Settings → Code security → Dependabot**

- Dependabot alerts：开启（发现已知漏洞时提醒）
- Dependabot security updates：开启（自动提交修复 PR）

命令：

```powershell
gh api --method PUT repos/yuanyi-wang/ProxySwitch/vulnerability-alerts
gh api --method PUT repos/yuanyi-wang/ProxySwitch/automated-security-fixes
```

## 2. 开启私密漏洞报告

`SECURITY.md` 里的 “Report a vulnerability” 链接依赖此开关。

界面：**Settings → Code security → Private vulnerability reporting → Enable**

```powershell
gh api --method PUT repos/yuanyi-wang/ProxySwitch/private-vulnerability-reporting
```

## 3. 开启 Secret scanning 与 Push protection

界面：**Settings → Code security → Secret scanning**

- Secret scanning：开启
- Push protection：开启（阻止把 Token、私钥推送到仓库）

```powershell
$body = @'
{
  "security_and_analysis": {
    "secret_scanning": { "status": "enabled" },
    "secret_scanning_push_protection": { "status": "enabled" }
  }
}
'@
$body | gh api --method PATCH repos/yuanyi-wang/ProxySwitch --input -
```

> 私钥、PFX 和 `target/signing/` 已在 `.gitignore` 之外单独说明：不要把
> `proxy-backup.json`、真实 SSID 或证书私钥提交进仓库。

## 4. 代码扫描（CodeQL）

本仓库使用**高级设置**（`.github/workflows/codeql.yml`），因此必须关闭
“Default setup”，否则会出现重复分析或配置冲突。

界面：**Settings → Code security → Code scanning → Tool configuration**

- 如果显示 Default setup：改为 **Advanced**，或先
  `gh api --method PATCH repos/yuanyi-wang/ProxySwitch/code-scanning/default-setup -f state=not-configured`
- 确认 Actions 中 `CodeQL` 工作流运行成功，并在 Security → Code scanning
  中看到结果

> Rust 的 CodeQL 目前以 `build-mode: none` 运行（不支持 manual build）。
> 如果仓库是 **私有** 且没有 GitHub Advanced Security，CodeQL 与
> Dependency Review 的上传步骤会被拒绝——此时要么启用 GHAS，要么删除
> 相应工作流，仅保留 `cargo-deny` 与 Dependabot。

## 5. 依赖审查（Dependency Review）

无需额外开关；GitHub 会对 PR 自动运行 `.github/workflows/dependency-review.yml`。
同样需要 **公开仓库或 GHAS**。

## 6. 分支保护 / Ruleset

界面：**Settings → Rules → Rulesets → New ruleset → New branch ruleset**

对 `main` 建议启用：

- Restrict deletions
- Block force pushes
- Require a pull request before merging
  - Required approvals: **1**
  - Dismiss stale pull request approvals when new commits are pushed
  - Require review from Code Owners（配合 `.github/CODEOWNERS`）
  - Require approval of the most recent reviewable push
- Require status checks to pass：
  - `Analyze (rust)`（CodeQL）
  - `Review dependency changes`（Dependency Review）
  - `cargo-deny (advisories, licenses, bans, sources)`
  - 勾选 “Require branches to be up to date before merging”
- Require conversation resolution before merging
- 可选：Require signed commits

如需用文件导入，Ruleset 编辑页支持 **Import a ruleset**，示例：

```json
{
  "name": "protect-main",
  "target": "branch",
  "enforcement": "active",
  "conditions": {
    "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] }
  },
  "rules": [
    { "type": "deletion" },
    { "type": "non_fast_forward" },
    { "type": "required_linear_history" },
    {
      "type": "pull_request",
      "parameters": {
        "required_approving_review_count": 1,
        "dismiss_stale_reviews_on_push": true,
        "require_code_owner_review": true,
        "require_last_push_approval": true,
        "required_review_thread_resolution": true
      }
    },
    {
      "type": "required_status_checks",
      "parameters": {
        "strict_required_status_checks_policy": true,
        "required_status_checks": [
          { "context": "Analyze (rust)" },
          { "context": "Review dependency changes" },
          { "context": "cargo-deny (advisories, licenses, bans, sources)" }
        ]
      }
    }
  ]
}
```

> 状态检查名称必须与 Actions 实际产生的名称一致；第一次运行工作流后，在
> 规则编辑页的下拉列表中直接选择最稳妥。

## 7. Actions 权限收紧

界面：**Settings → Actions → General**

- Actions permissions：仅允许本仓库使用的 Action，或选择
  “Allow select actions and reusable workflows” 并限制为 GitHub 官方
  Action 与白名单（本仓库用到 `actions/*`、`github/*`、`ossf/*`、
  `EmbarkStudios/*`）。
- Workflow permissions：选择 **Read repository contents and packages
  permissions**（默认只读），需要写权限的作业已在 YAML 中显式声明。
- 取消勾选 “Allow GitHub Actions to create and approve pull requests”。

## 8. 组织/账户级措施

- 为维护者账号启用 **2FA**（组织可强制 Require two-factor authentication）。
- 限制 **GitHub App** 与 **OAuth App** 访问。
- 定期审查 **Settings → Sessions** 与 **Personal access tokens**。

## 9. 发布与供应链

- 发布前在本地执行：

```powershell
cargo test --lib
cargo deny check
```

- 发布二进制必须签名并加时间戳（见 `scripts/sign.ps1` 与 README 的“数字签名”）。
- 在 Release 说明中给出 `SHA-256`，便于用户核对。
- 可选：为发布工作流增加 `actions/attest-build-provenance` 生成构建来源证明。

## 10. 定期复查

- 每周：处理 Dependabot PR、查看 Code scanning / Dependabot 告警。
- 每月：复核 Ruleset 与 Actions 白名单、检查是否有过期的 `deny.toml`
  忽略项（`ignore` 必须带原因和到期日）。
- 每次发版：确认签名、时间戳、哈希与 Release 说明一致。
