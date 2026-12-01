# Manual signing of a release manifest, on the machine that holds the private key. Never in CI.
#
#   ./installer/scripts/sign-release.ps1 -Manifest dist\zanryo-release.json `
#       -Key "$env:USERPROFILE\.zanryo-release\zanryo-release.key" `
#       -Installer dist\Zanryo-Installer.exe [-Archive dist\Zanryo-<version>-windows-x64.zip]
#
# The key password is asked here (hidden input) and never passed on the command line.
# Then checks the signature with the installer that will be distributed (its embedded public key).
#
# Each installer only accepts its own platform's manifest and package. A Linux manifest
# (zanryo-release-linux-x64.json) signed on Windows cannot be checked there: the script then signs,
# says so, and prints the command to run with Zanryo-Installer-linux-x64 on Linux (or WSL) before
# publishing.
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
$manifestLinux = (Split-Path -Leaf $manifestPath) -eq 'zanryo-release-linux-x64.json'
$onLinux = [bool](Get-Variable IsLinux -ValueOnly -ErrorAction SilentlyContinue)
# The installer can run here, and it is the one of the manifest's platform.
$canVerify = $manifestLinux -eq $onLinux

function Invoke-Installer([string[]]$Arguments) {
    # The installer is a GUI-subsystem program on Windows: wait for it and read its output explicitly.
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

if ($canVerify) {
    $keyId = Invoke-Installer @('--release-key')
    if ($keyId.Code -ne 0) { throw "This installer embeds no release key: $($keyId.Text)" }
    Write-Host "Installer key: $($keyId.Text)"
}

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
if (!$canVerify) {
    Write-Warning "Signed but NOT verified: this manifest is for another platform than this system."
    Write-Host 'Before publishing, check it with the installer of its platform, for example on Linux or WSL:'
    Write-Host "  ./Zanryo-Installer-linux-x64 --verify-release <manifest> <manifest>.sig [<zip>]"
    Write-Host "Signed: $manifestPath.sig"
    return
}
$verify = Invoke-Installer $arguments
if ($verify.Code -ne 0) { throw "Signed manifest refused by the installer: $($verify.Text)" }
Write-Host $verify.Text
Write-Host "Signed: $manifestPath.sig. Publish both files on the channel release (see installer/README.md)."
