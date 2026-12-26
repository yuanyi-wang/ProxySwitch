[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$ExePath,
    [switch]$SelfSigned,
    [string]$Thumbprint = '',
    [string]$PfxPath = '',
    [string]$TimestampUrl = 'http://timestamp.digicert.com'
)

# Authenticode-sign a ProxySwitch executable with signtool.exe from the Windows SDK.
#
# Modes (choose exactly one):
#   -SelfSigned
#       Use (or create) the development certificate "CN=ProxySwitch Development"
#       in Cert:\CurrentUser\My. This is NOT a publicly trusted certificate and
#       is never added to a trust store by this script.
#   -Thumbprint <SHA1>
#       Use an existing code-signing certificate with private key in CurrentUser\My.
#   -PfxPath C:\secure\codesign.pfx
#       Use a PFX. The password is read from $env:PROXYSWITCH_PFX_PASSWORD so it
#       is not placed in the script arguments or written to disk.
#
# The executable is always signed with SHA-256 and optionally RFC 3161
# timestamped. An untrusted self-signed chain reports status "UnknownError"
# (untrusted root) in Get-AuthenticodeSignature even though the signature is
# cryptographically present; production distribution needs a publicly trusted
# code-signing certificate.

$ErrorActionPreference = 'Stop'

$modeCount = 0
if ($SelfSigned) { $modeCount++ }
if ($Thumbprint) { $modeCount++ }
if ($PfxPath) { $modeCount++ }
if ($modeCount -ne 1) {
    throw 'Choose exactly one signing mode: -SelfSigned, -Thumbprint or -PfxPath.'
}

$exe = (Resolve-Path -LiteralPath $ExePath).Path
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "Executable not found: $ExePath"
}
if ([IO.Path]::GetExtension($exe).ToLowerInvariant() -ne '.exe') {
    throw "Refusing to sign a non-.exe file: $exe"
}

$signtoolCandidates = New-Object System.Collections.Generic.List[string]
$signtoolCommand = Get-Command signtool.exe -ErrorAction SilentlyContinue
if ($signtoolCommand) { $signtoolCandidates.Add($signtoolCommand.Source) }
$sdkBin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
if (Test-Path -LiteralPath $sdkBin) {
    Get-ChildItem -LiteralPath $sdkBin -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        ForEach-Object {
            $candidate = Join-Path $_.FullName 'x64\signtool.exe'
            if (Test-Path -LiteralPath $candidate) { $signtoolCandidates.Add($candidate) }
        }
}
$signtool = $signtoolCandidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $signtool) {
    throw 'signtool.exe was not found. Install the Windows SDK (Signing Tools) or add signtool.exe to PATH.'
}
Write-Host "Using signtool: $signtool"
Write-Host "Target: $exe"

$signArgs = @('sign', '/fd', 'SHA256')

if ($SelfSigned) {
    $subject = 'CN=ProxySwitch Development'
    $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert -ErrorAction SilentlyContinue |
        Where-Object { $_.Subject -eq $subject -and $_.HasPrivateKey } |
        Sort-Object NotAfter -Descending |
        Select-Object -First 1
    if (-not $cert) {
        Write-Host 'Creating self-signed development code-signing certificate...'
        $cert = New-SelfSignedCertificate `
            -Type CodeSigningCert `
            -Subject $subject `
            -FriendlyName 'ProxySwitch Development Code Signing' `
            -CertStoreLocation 'Cert:\CurrentUser\My' `
            -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
            -NotBefore (Get-Date).AddMinutes(-5) -NotAfter (Get-Date).AddYears(3) `
            -KeyExportPolicy NonExportable
    }
    $thumb = $cert.Thumbprint
    $cerPath = Join-Path (Split-Path -Parent $exe) ((Split-Path -Leaf $exe) -replace '\.exe$', '-Development-CodeSigning.cer')
    [IO.File]::WriteAllBytes($cerPath, $cert.Export([Security.Cryptography.X509Certificates.X509ContentType]::Cert))
    Write-Host "Signer: $($cert.Subject) [$thumb]"
    Write-Host "Public certificate exported to: $cerPath"
    $signArgs += @('/sha1', $thumb, $exe)
}
elseif ($Thumbprint) {
    $thumb = ($Thumbprint -replace '\s', '').ToUpperInvariant()
    $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert -ErrorAction SilentlyContinue |
        Where-Object { $_.Thumbprint -eq $thumb -and $_.HasPrivateKey } |
        Select-Object -First 1
    if (-not $cert) {
        throw "No code-signing certificate with private key and thumbprint $thumb was found in Cert:\CurrentUser\My."
    }
    Write-Host "Signer: $($cert.Subject) [$thumb]"
    $signArgs += @('/sha1', $thumb, $exe)
}
else {
    $pfx = (Resolve-Path -LiteralPath $PfxPath).Path
    $password = $env:PROXYSWITCH_PFX_PASSWORD
    if ($null -eq $password) {
        throw 'Set the PFX password in the PROXYSWITCH_PFX_PASSWORD environment variable before using -PfxPath.'
    }
    $signArgs += @('/f', $pfx, '/p', $password, $exe)
}

& $signtool @signArgs
if ($LASTEXITCODE -ne 0) {
    throw "signtool sign failed with exit code $LASTEXITCODE."
}

if ($TimestampUrl) {
    & $signtool timestamp /tr $TimestampUrl /td SHA256 $exe
    if ($LASTEXITCODE -ne 0) {
        Write-Warning 'The executable is signed, but timestamping failed. It has no trusted timestamp.'
    }
}

$signature = Get-AuthenticodeSignature -FilePath $exe
Write-Host ''
Write-Host "Signature status: $($signature.Status)"
Write-Host "Status message:   $($signature.StatusMessage)"
if ($signature.SignerCertificate) {
    Write-Host "Signer subject:   $($signature.SignerCertificate.Subject)"
    Write-Host "Signer thumbprint:$($signature.SignerCertificate.Thumbprint)"
}
if ($signature.TimeStamperCertificate) {
    Write-Host "Timestamp signer: $($signature.TimeStamperCertificate.Subject)"
}
if (-not $signature.SignerCertificate) {
    throw 'No signer certificate was found after signing.'
}
if ($signature.Status -ne 'Valid') {
    Write-Host ''
    Write-Host 'Note: the signature is present, but Windows reported it as not trusted.'
    Write-Host 'A self-signed development certificate must be trusted separately (and is never trusted automatically).'
}
