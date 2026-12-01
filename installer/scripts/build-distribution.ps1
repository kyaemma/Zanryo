# Builds the Desktop ZIP, its release manifest (unsigned) and the GPUI installer, for Windows or
# Linux (PowerShell 7 on both). No NSIS, package manager, release creation, upload or signing:
# signing is manual, see sign-release.ps1.
#
# The installer is not tied to a Desktop version: it embeds only the release public key and reads
# the signed manifest of its channel. Rebuild it only when the installer itself changes.
#
# Each platform builds on its own system: Windows x64 (MSVC) for windows, Linux x64 for linux.
# Linux builds should run on the oldest supported glibc (Ubuntu 22.04 in CI): the binaries then
# run on newer distributions too.
param(
    # Desktop version; read from app/src-tauri/tauri.conf.json when omitted.
    [string]$Version,
    # Target platform; the current system by default.
    [ValidateSet('windows', 'linux')][string]$Platform = $(if ($IsLinux) { 'linux' } else { 'windows' }),
    [string]$Output = 'dist-desktop',
    # Release public key embedded in the installer (never the private key).
    [string]$PublicKey = 'installer/keys/release.pub',
    # Control build (CI): the installer embeds no key and refuses to install anything.
    [switch]$NoReleaseKey,
    # Desktop ZIP and manifest only, no installer.
    [switch]$DesktopOnly,
    [int]$ExpiresInDays = 180
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$linux = $Platform -eq 'linux'
$onLinux = [bool](Get-Variable IsLinux -ValueOnly -ErrorAction SilentlyContinue)
if ($linux -ne $onLinux) { throw "Build ${Platform} on ${Platform}: cross builds are not supported" }
$triple = if ($linux) { 'x86_64-unknown-linux-gnu' } else { 'x86_64-pc-windows-msvc' }
$suffix = if ($linux) { 'linux-x64' } else { 'windows-x64' }
$appName = if ($linux) { 'app' } else { 'app.exe' }
$manifestName = if ($linux) { 'zanryo-release-linux-x64.json' } else { 'zanryo-release.json' }
$installerName = if ($linux) { 'Zanryo-Installer-linux-x64' } else { 'Zanryo-Installer.exe' }
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
Push-Location $repo
$workspace = $null
$previousKey = $env:ZANRYO_RELEASE_PUBKEY
$previousFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
try {
    $dirty = git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -or $dirty) { throw 'Distribution builds require a clean tracked checkout so SOURCE.txt identifies the built code' }
    $conf = Get-Content app/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
    if (!$Version) { $Version = $conf.version }
    if ($Version -notmatch '^\d+\.\d+\.\d+(-beta\.\d+)?$') { throw 'Unsupported version format' }
    if (Test-Path -LiteralPath $Output) { throw "Output already exists: $Output. Choose a fresh directory." }
    # Desktop manifests only: the installer has its own version (installer/Cargo.toml).
    $pkg = Get-Content app/package.json -Raw | ConvertFrom-Json
    $match = [regex]::Match((Get-Content app/src-tauri/Cargo.toml -Raw), '(?m)^version = "([^"]+)"')
    if ($match.Groups[1].Value -ne $Version -or $conf.version -ne $Version -or $pkg.version -ne $Version) { throw "Desktop version mismatch: expected $Version in tauri.conf.json, package.json and Cargo.toml" }
    if (!$DesktopOnly) {
        if ($NoReleaseKey) {
            $env:ZANRYO_RELEASE_PUBKEY = 'none'
        } else {
            if (!(Test-Path -LiteralPath $PublicKey)) { throw "Release public key not found: $PublicKey. Generate it (installer/README.md, 'Release key') or pass -NoReleaseKey for a control build." }
            $env:ZANRYO_RELEASE_PUBKEY = (Resolve-Path -LiteralPath $PublicKey).Path
        }
    }
    Push-Location app
    try {
        bun install --frozen-lockfile
        if ($LASTEXITCODE) { throw 'bun install failed' }
        bun run tauri build --no-bundle --target $triple -- --locked
        if ($LASTEXITCODE) { throw 'Desktop build failed' }
    } finally { Pop-Location }
    $metadata = cargo metadata --manifest-path app/src-tauri/Cargo.toml --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $desktop = Join-Path $metadata.target_directory "$triple/release/$appName"
    if (!(Test-Path -LiteralPath $desktop)) { throw "Built executable not found: $desktop" }
    $workspace = New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) ('zanryo-package-' + [guid]::NewGuid()))
    $payload = New-Item -ItemType Directory (Join-Path $workspace 'payload')
    Copy-Item -LiteralPath $desktop -Destination (Join-Path $payload $appName)
    if ($linux) {
        # 256 px PNG: referenced by the .desktop entries the installer writes.
        Copy-Item -LiteralPath 'app/src-tauri/icons/128x128@2x.png' -Destination (Join-Path $payload 'icon.png')
    } else {
        Copy-Item -LiteralPath 'app/src-tauri/icons/icon.ico' -Destination $payload
    }
    Copy-Item LICENSE,THIRD_PARTY_NOTICES.md -Destination $payload
    & "$PSScriptRoot/write-notices.ps1" -Destination (Join-Path $payload "DEPENDENCY_LICENSES.txt") -Platform $Platform
    $commit = git rev-parse HEAD
    if ($LASTEXITCODE) { throw 'git revision unavailable' }
    "Corresponding source (AGPL-3.0-only): https://github.com/kyaemma/Zanryo/tree/$commit`nBuild: $Version $suffix" | Set-Content -Encoding utf8 (Join-Path $payload 'SOURCE.txt')
    $out = New-Item -ItemType Directory $Output
    $asset = "Zanryo-$Version-$suffix.zip"
    Compress-Archive -Path (Join-Path $payload '*') -DestinationPath (Join-Path $out $asset)
    $archive = Get-Item (Join-Path $out $asset)
    $manifestPath = Join-Path $out.FullName $manifestName
    & "$PSScriptRoot/new-release-manifest.ps1" -Archive $archive.FullName -Version $Version -Platform $Platform -Output $manifestPath -ExpiresInDays $ExpiresInDays
    if (!$DesktopOnly) {
        if (!$linux) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "-C target-feature=+crt-static" }
        cargo build --manifest-path installer/Cargo.toml --release --locked --target $triple
        if ($LASTEXITCODE) { throw 'GPUI build failed' }
        $metadata = cargo metadata --manifest-path installer/Cargo.toml --format-version 1 --no-deps | ConvertFrom-Json
        if ($LASTEXITCODE) { throw 'cargo metadata failed' }
        $built = if ($linux) { 'zanryo-installer' } else { 'zanryo-installer.exe' }
        $installer = Join-Path $out $installerName
        Copy-Item (Join-Path $metadata.target_directory "$triple/release/$built") $installer
        if ($linux) {
            chmod 755 $installer
            if ($LASTEXITCODE) { throw 'chmod failed' }
        }
        # The distributed binary checks the manifest rules and the actual ZIP (no signature yet).
        $info = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $installer).Path)
        $info.Arguments = "--check-release `"$manifestPath`" `"$($archive.FullName)`""
        $info.UseShellExecute = $false
        $info.RedirectStandardOutput = $true
        $info.RedirectStandardError = $true
        $process = [Diagnostics.Process]::Start($info)
        $report = $process.StandardOutput.ReadToEnd() + $process.StandardError.ReadToEnd()
        $process.WaitForExit()
        if ($process.ExitCode -ne 0) { throw "Installer refused the built manifest or ZIP: $report" }
        Write-Host $report.Trim()
    }
    # Windows keeps its historical asset names. Linux suffixes the files that differ per platform,
    # so both distributions can sit in the same GitHub release.
    $tag = if ($linux) { "-$suffix" } else { '' }
    Copy-Item (Join-Path $payload 'LICENSE'),(Join-Path $payload 'THIRD_PARTY_NOTICES.md') -Destination $out
    Copy-Item (Join-Path $payload 'DEPENDENCY_LICENSES.txt') (Join-Path $out "DEPENDENCY_LICENSES$tag.txt")
    Copy-Item (Join-Path $payload 'SOURCE.txt') (Join-Path $out "SOURCE$tag.txt")
    Get-ChildItem $out -File | Where-Object Name -ne $manifestName | Sort-Object Name | ForEach-Object {
        "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
    } | Set-Content -Encoding ascii (Join-Path $out "SHA256SUMS$tag.txt")
    Write-Host "Distribution prepared in $($out.FullName). The manifest is unsigned: sign it by hand (installer/scripts/sign-release.ps1)."
} finally {
    $env:ZANRYO_RELEASE_PUBKEY = $previousKey
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $previousFlags
    if ($null -ne $workspace) {
        $target = [IO.Path]::GetFullPath($workspace.FullName)
        $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
        if (!$target.StartsWith($tempRoot, [StringComparison]::OrdinalIgnoreCase) -or $workspace.Name -notlike 'zanryo-package-*') { throw 'Unexpected cleanup target' }
        Remove-Item -LiteralPath $target -Recurse -Force
    }
    Pop-Location
}
