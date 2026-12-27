[CmdletBinding()]
param(
    # owner/repo. Defaults to the origin remote of the current repository.
    [string]$Repo = '',
    # Print the planned API calls without changing anything.
    [switch]$DryRun,
    # Also create a "protect-main" ruleset (needs admin on the repository).
    [switch]$ApplyRuleset,
    # Add the CI status checks to the ruleset. Only use after the workflows
    # have run at least once, otherwise merging may be blocked by checks that
    # GitHub has never seen.
    [switch]$RequireChecks
)

<#
Applies the repository settings that cannot live in version control:

  * Dependabot alerts
  * Dependabot security updates
  * Private vulnerability reporting
  * Secret scanning + push protection
  * Code scanning default setup disabled (this repo uses an advanced workflow)
  * Default GITHUB_TOKEN permissions set to read-only
  * Optional "protect-main" branch ruleset

Prerequisites:
  gh auth login        # needs "repo" and "admin:repo_hook"/admin rights

The script is idempotent: running it again only re-applies the same settings.
Every step reports its own result, and a failure in one step does not stop the
others.
#>

# Native commands such as `gh` write diagnostics to stderr, which PowerShell
# 5.1 turns into terminating errors under 'Stop'. Failures are handled
# explicitly through exit codes and `throw` below instead.
$ErrorActionPreference = 'Continue'

function Write-Step([string]$Message) {
    Write-Host ''
    Write-Host "== $Message" -ForegroundColor Cyan
}

function Resolve-Repo {
    if ($Repo) { return $Repo }
    $remote = (git remote get-url origin 2>$null)
    if (-not $remote) { throw 'No origin remote and -Repo was not provided.' }
    if ($remote -match 'github\.com[:/](?<owner>[^/]+)/(?<name>[^/.]+?)(\.git)?$') {
        return "$($Matches.owner)/$($Matches.name)"
    }
    throw "Cannot parse a GitHub owner/repo from origin: $remote"
}

function Invoke-GhApi {
    param(
        [Parameter(Mandatory)][string]$Method,
        [Parameter(Mandatory)][string]$Path,
        [string]$Body = ''
    )
    $arguments = @('api', '--method', $Method, $Path)
    if ($Body) { $arguments += @('--input', '-') }

    if ($DryRun) {
        Write-Host ("  [dry-run] gh " + ($arguments -join ' '))
        if ($Body) { Write-Host "  [dry-run] body: $Body" }
        return $null
    }

    try {
        if ($Body) {
            $result = $Body | & gh @arguments 2>&1
        } else {
            $result = & gh @arguments 2>&1
        }
        if ($LASTEXITCODE -ne 0) {
            throw ($result | Out-String).Trim()
        }
        return $result
    } catch {
        Write-Host "  FAILED: $($_.Exception.Message)" -ForegroundColor Yellow
        return $null
    }
}

Write-Step 'Checking GitHub CLI authentication'
# Run through cmd so stderr from `gh` is not surfaced as a PowerShell error
# record; only the exit code matters here.
$authOutput = (cmd /c 'gh auth status 2>&1') | Out-String
$authOk = ($LASTEXITCODE -eq 0)
if ($authOk) {
    Write-Host $authOutput.Trim()
} elseif (-not $DryRun) {
    Write-Host $authOutput.Trim() -ForegroundColor Yellow
    throw 'gh is not authenticated. Run "gh auth login" first.'
} else {
    Write-Host 'Not authenticated (ignored because -DryRun was used).' -ForegroundColor Yellow
}

$repo = Resolve-Repo
Write-Host "Repository: $repo"

$repoInfo = Invoke-GhApi -Method GET -Path "repos/$repo"
$isPrivate = $false
if ($repoInfo) {
    $info = $repoInfo | ConvertFrom-Json
    $isPrivate = [bool]$info.private
    Write-Host "Visibility: $(if ($isPrivate) { 'private' } else { 'public' })"
    if ($isPrivate) {
        Write-Warning 'Code scanning (CodeQL) and dependency review need GitHub Advanced Security on private repositories. Secret scanning and private vulnerability reporting may also be unavailable.'
    }
}

Write-Step 'Enable Dependabot alerts'
Invoke-GhApi -Method PUT -Path "repos/$repo/vulnerability-alerts" | Out-Null

Write-Step 'Enable Dependabot security updates'
Invoke-GhApi -Method PUT -Path "repos/$repo/automated-security-fixes" | Out-Null

Write-Step 'Enable private vulnerability reporting'
Invoke-GhApi -Method PUT -Path "repos/$repo/private-vulnerability-reporting" | Out-Null

Write-Step 'Enable secret scanning and push protection'
$body = @'
{"security_and_analysis":{"secret_scanning":{"status":"enabled"},"secret_scanning_push_protection":{"status":"enabled"}}}
'@
Invoke-GhApi -Method PATCH -Path "repos/$repo" -Body $body | Out-Null

Write-Step 'Disable CodeQL default setup (an advanced workflow is used instead)'
Invoke-GhApi -Method PATCH -Path "repos/$repo/code-scanning/default-setup" `
    -Body '{"state":"not-configured"}' | Out-Null

Write-Step 'Set default workflow token permissions to read-only'
Invoke-GhApi -Method PUT -Path "repos/$repo/actions/permissions/workflow" `
    -Body '{"default_workflow_permissions":"read","can_approve_pull_request_reviews":false}' | Out-Null

if ($ApplyRuleset) {
    Write-Step 'Create or update the protect-main ruleset'
    $rules = @(
        @{ type = 'deletion' }
        @{ type = 'non_fast_forward' }
        @{ type = 'required_linear_history' }
        @{
            type = 'pull_request'
            parameters = @{
                required_approving_review_count   = 1
                dismiss_stale_reviews_on_push     = $true
                require_code_owner_review         = $true
                require_last_push_approval        = $true
                required_review_thread_resolution = $true
            }
        }
    )

    if ($RequireChecks) {
        $rules += @{
            type = 'required_status_checks'
            parameters = @{
                strict_required_status_checks_policy = $true
                required_status_checks = @(
                    @{ context = 'Analyze (rust)' }
                    @{ context = 'Review dependency changes' }
                    @{ context = 'cargo-deny (advisories, licenses, bans, sources)' }
                )
            }
        }
    }

    $ruleset = @{
        name        = 'protect-main'
        target      = 'branch'
        enforcement = 'active'
        conditions  = @{ ref_name = @{ include = @('~DEFAULT_BRANCH'); exclude = @() } }
        rules       = $rules
    } | ConvertTo-Json -Depth 10 -Compress

    # Update in place when it already exists, otherwise create it.
    $existing = Invoke-GhApi -Method GET -Path "repos/$repo/rulesets"
    $existingId = $null
    if ($existing) {
        $match = @($existing | ConvertFrom-Json) | Where-Object { $_.name -eq 'protect-main' } | Select-Object -First 1
        if ($match) { $existingId = $match.id }
    }
    if ($existingId) {
        Invoke-GhApi -Method PUT -Path "repos/$repo/rulesets/$existingId" -Body $ruleset | Out-Null
    } else {
        Invoke-GhApi -Method POST -Path "repos/$repo/rulesets" -Body $ruleset | Out-Null
    }
}

Write-Step 'Done'
if ($DryRun) {
    Write-Host 'Dry run only: nothing was changed.' -ForegroundColor Yellow
} else {
    Write-Host 'Review the output above for any FAILED steps.' -ForegroundColor Green
    Write-Host 'Next: push the security commit and check the Security tab.'
}
