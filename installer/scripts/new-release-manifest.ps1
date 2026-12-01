# Writes the release manifest for a Desktop ZIP (unsigned). Sign it afterwards with sign-release.ps1.
# Also used to renew a publication (new serial and expiry) without rebuilding anything.
# Each platform has its own manifest: zanryo-release.json (Windows) and
# zanryo-release-linux-x64.json (Linux), same format, same key.
param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$Version,
    [ValidateSet('windows', 'linux')][string]$Platform = 'windows',
    # Default: the manifest name of the platform, in the current directory.
    [string]$Output,
    # Monotonic rank: a manifest below the installed one is refused. Default: UTC time, yyyyMMddHHmm.
    [uint64]$Serial = [uint64]([DateTime]::UtcNow.ToString('yyyyMMddHHmm')),
    [int]$ExpiresInDays = 180,
    # Oldest installer able to read this manifest (the first with signed manifests by default).
    [string]$MinimumInstaller = '0.1.0-beta.1',
    [string]$Channel = 'beta'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($Version -notmatch '^\d+\.\d+\.\d+(-beta\.\d+)?$') { throw "Unsupported Desktop version: $Version" }
if ($ExpiresInDays -lt 1 -or $ExpiresInDays -gt 400) { throw 'ExpiresInDays must be between 1 and 400' }
$suffix = @{ windows = 'windows-x64'; linux = 'linux-x64' }[$Platform]
if (!$Output) { $Output = @{ windows = 'zanryo-release.json'; linux = 'zanryo-release-linux-x64.json' }[$Platform] }
$zip = Get-Item -LiteralPath $Archive
$asset = "Zanryo-$Version-$suffix.zip"
if ($zip.Name -ne $asset) { throw "Archive must be named $asset" }
$manifest = [ordered]@{
    schema = 1
    channel = $Channel
    serial = $Serial
    expires = [DateTime]::UtcNow.AddDays($ExpiresInDays).ToString('yyyy-MM-dd')
    minimum_installer = $MinimumInstaller
    desktop = [ordered]@{
        version = $Version
        url = "https://github.com/kyaemma/Zanryo/releases/download/v$Version/$asset"
        sha256 = (Get-FileHash -LiteralPath $zip.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        size = $zip.Length
    }
}
# No BOM, LF only: the signature covers these exact bytes.
$json = ($manifest | ConvertTo-Json -Depth 4) -replace "`r`n", "`n"
[IO.File]::WriteAllText([IO.Path]::GetFullPath($Output), "$json`n", [Text.UTF8Encoding]::new($false))
Write-Host "Manifest written: $Output (serial $Serial, expires $($manifest.expires))"
