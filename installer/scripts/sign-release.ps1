# Manual signing of a release manifest, on the machine that holds the private key. Never in CI.
#
#   ./installer/scripts/sign-release.ps1 -Manifest dist\zanryo-release.json `
#       -Key "$env:USERPROFILE\.zanryo-release\zanryo-release.key" `
#       -Installer dist\Zanryo-Installer.exe [-Archive dist\Zanryo-<version>-windows-x64.zip]
#
# The key password is asked here (hidden input) and never passed on the command line.
# Then checks the signature with the installer that will be distributed (its embedded public key).
param(
    [Parameter(Mandatory)][string]$Manifest,
    [Parameter(Mandatory)][string]$Key,
    [Parameter(Mandatory)][string]$Installer,
    [string]$Archive
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
$manifestPath = (Resolve-Path -LiteralPath $Manifest).Path
$keyPath = (Resolve-Path -LiteralPath $Key).Path
$installerPath = (Resolve-Path -LiteralPath $Installer).Path
if ($keyPath.StartsWith($repo, [StringComparison]::OrdinalIgnoreCase)) { throw 'The private key must live outside the repository' }
if ((Get-Content -LiteralPath $keyPath -Raw).Trim().Length -lt 256) { throw "$Key looks like a public key; pass the private key file" }

function Invoke-Installer([string[]]$Arguments) {
    # The installer is a GUI-subsystem program: wait for it and read its output explicitly.
    $info = [Diagnostics.ProcessStartInfo]::new($installerPath)
    # Works in Windows PowerShell 5.1 too (no ArgumentList there). Paths never contain quotes.
    $info.Arguments = ($Arguments | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($info)
    $out = $process.StandardOutput.ReadToEnd() + $process.StandardError.ReadToEnd()
    $process.WaitForExit()
    [pscustomobject]@{ Code = $process.ExitCode; Text = $out.Trim() }
}

$keyId = Invoke-Installer @('--release-key')
if ($keyId.Code -ne 0) { throw "This installer embeds no release key: $($keyId.Text)" }
Write-Host "Installer key: $($keyId.Text)"

# `tauri signer` does not prompt: it assumes an empty password. Ask here, hidden, and hand it over
# through its environment variable for this call only.
$secure = Read-Host -AsSecureString 'Release key password'
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
$previous = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
Push-Location (Join-Path $repo 'app')
try {
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
    bun run tauri signer sign -f $keyPath $manifestPath
    if ($LASTEXITCODE) { throw 'Signing failed (wrong password?)' }
} finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
    if ($null -ne $previous) { $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $previous } else { Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue }
    Pop-Location
}

$arguments = @('--verify-release', $manifestPath, "$manifestPath.sig")
if ($Archive) { $arguments += (Resolve-Path -LiteralPath $Archive).Path }
$verify = Invoke-Installer $arguments
if ($verify.Code -ne 0) { throw "Signed manifest refused by the installer: $($verify.Text)" }
Write-Host $verify.Text
Write-Host "Signed: $manifestPath.sig. Publish both files on the channel release (see installer/README.md)."
