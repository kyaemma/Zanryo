# Builds the Desktop ZIP, its release manifest (unsigned) and the GPUI installer.
# No NSIS, release creation, upload or signing: signing is manual, see sign-release.ps1.
#
# The installer is not tied to a Desktop version: it embeds only the release public key and reads
# the signed manifest of its channel. Rebuild it only when the installer itself changes.
param(
    # Desktop version; read from app/src-tauri/tauri.conf.json when omitted.
    [string]$Version,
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
        bun run tauri build --no-bundle --target x86_64-pc-windows-msvc -- --locked
        if ($LASTEXITCODE) { throw 'Desktop build failed' }
    } finally { Pop-Location }
    $metadata = cargo metadata --manifest-path app/src-tauri/Cargo.toml --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $desktop = Join-Path $metadata.target_directory 'x86_64-pc-windows-msvc/release/app.exe'
    if (!(Test-Path -LiteralPath $desktop)) { throw "Built executable not found: $desktop" }
    $workspace = New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) ('zanryo-package-' + [guid]::NewGuid()))
    $payload = New-Item -ItemType Directory (Join-Path $workspace 'payload')
    Copy-Item -LiteralPath $desktop -Destination (Join-Path $payload 'app.exe')
    Copy-Item app/src-tauri/icons/icon.ico,LICENSE,THIRD_PARTY_NOTICES.md -Destination $payload
    & "$PSScriptRoot/write-notices.ps1" -Destination (Join-Path $payload "DEPENDENCY_LICENSES.txt")
    $commit = git rev-parse HEAD
    if ($LASTEXITCODE) { throw 'git revision unavailable' }
    "Corresponding source (AGPL-3.0-only): https://github.com/kyaemma/Zanryo/tree/$commit`nBuild: $Version windows-x64" | Set-Content -Encoding utf8 (Join-Path $payload 'SOURCE.txt')
    $out = New-Item -ItemType Directory $Output
    $asset = "Zanryo-$Version-windows-x64.zip"
    Compress-Archive -Path (Join-Path $payload '*') -DestinationPath (Join-Path $out $asset)
    $archive = Get-Item (Join-Path $out $asset)
    $manifestPath = Join-Path $out.FullName 'zanryo-release.json'
    & "$PSScriptRoot/new-release-manifest.ps1" -Archive $archive.FullName -Version $Version -Output $manifestPath -ExpiresInDays $ExpiresInDays
    if (!$DesktopOnly) {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "-C target-feature=+crt-static"
        cargo build --manifest-path installer/Cargo.toml --release --locked --target x86_64-pc-windows-msvc
        if ($LASTEXITCODE) { throw 'GPUI build failed' }
        $metadata = cargo metadata --manifest-path installer/Cargo.toml --format-version 1 --no-deps | ConvertFrom-Json
        if ($LASTEXITCODE) { throw 'cargo metadata failed' }
        $installer = Join-Path $out 'Zanryo-Installer.exe'
        Copy-Item (Join-Path $metadata.target_directory 'x86_64-pc-windows-msvc/release/zanryo-installer.exe') $installer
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
    Copy-Item (Join-Path $payload 'LICENSE'),(Join-Path $payload 'THIRD_PARTY_NOTICES.md'),(Join-Path $payload 'DEPENDENCY_LICENSES.txt'),(Join-Path $payload 'SOURCE.txt') -Destination $out
    Get-ChildItem $out -File | Where-Object Name -ne 'zanryo-release.json' | Sort-Object Name | ForEach-Object {
        "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
    } | Set-Content -Encoding ascii (Join-Path $out 'SHA256SUMS.txt')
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
