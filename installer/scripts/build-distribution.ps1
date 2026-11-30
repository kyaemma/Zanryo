# Builds a bound installer and its exact payload. No NSIS, release creation or upload.
param([string]$Version = '0.1.0-beta.1', [string]$Output = 'dist-desktop')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
Push-Location $repo
$workspace = $null
$previousManifest = $env:ZANRYO_PACKAGE_MANIFEST
$previousFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
try {
    $dirty = git status --porcelain --untracked-files=no
    if ($LASTEXITCODE -or $dirty) { throw 'Distribution builds require a clean tracked checkout so SOURCE.txt identifies the built code' }
    if ($Version -notmatch '^\d+\.\d+\.\d+(-beta\.\d+)?$') { throw 'Unsupported version format' }
    if (Test-Path -LiteralPath $Output) { throw "Output already exists: $Output. Choose a fresh directory." }
    $conf = Get-Content app/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
    $pkg = Get-Content app/package.json -Raw | ConvertFrom-Json
    foreach ($path in @('app/src-tauri/Cargo.toml', 'installer/Cargo.toml')) {
        $match = [regex]::Match((Get-Content $path -Raw), '(?m)^version = "([^"]+)"')
        if ($match.Groups[1].Value -ne $Version) { throw "Version mismatch in $path" }
    }
    if ($conf.version -ne $Version -or $pkg.version -ne $Version) { throw 'Frontend/Tauri version mismatch' }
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
    $manifest = [ordered]@{
        version = $Version
        url = "https://github.com/kyaemma/Zanryo/releases/download/v$Version/$asset"
        sha256 = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLowerInvariant()
        size = $archive.Length
    }
    $manifestPath = Join-Path $out 'package.json'
    $manifest | ConvertTo-Json | Set-Content -Encoding utf8 $manifestPath
    # Rust's JSON parser doesn't accept the BOM emitted by older Windows PowerShell.
    [IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
    $env:ZANRYO_PACKAGE_MANIFEST = $manifestPath
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "-C target-feature=+crt-static"
    cargo build --manifest-path installer/Cargo.toml --release --locked --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE) { throw 'GPUI build failed' }
    $metadata = cargo metadata --manifest-path installer/Cargo.toml --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    Copy-Item (Join-Path $metadata.target_directory 'x86_64-pc-windows-msvc/release/zanryo-installer.exe') (Join-Path $out "Zanryo-Installer-$Version-windows-x64.exe")
    # Exercise the actual distributed binary against the actual ZIP, without installation.
    $verify = [Diagnostics.ProcessStartInfo]::new()
    $verify.FileName = Join-Path $out "Zanryo-Installer-$Version-windows-x64.exe"
    $verify.UseShellExecute = $false
    $verify.CreateNoWindow = $true
    $verify.ArgumentList.Add('--verify-package')
    $verify.ArgumentList.Add($archive.FullName)
    $process = [Diagnostics.Process]::Start($verify)
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw 'Bound installer refused its built ZIP' }
    Copy-Item (Join-Path $payload 'LICENSE'),(Join-Path $payload 'THIRD_PARTY_NOTICES.md'),(Join-Path $payload 'DEPENDENCY_LICENSES.txt'),(Join-Path $payload 'SOURCE.txt') -Destination $out
    Get-ChildItem $out -File | Sort-Object Name | ForEach-Object {
        "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
    } | Set-Content -Encoding ascii (Join-Path $out 'SHA256SUMS.txt')
    Write-Host "Distribution prepared in $($out.FullName). Draft assets cannot be downloaded by end users."
} finally {
    $env:ZANRYO_PACKAGE_MANIFEST = $previousManifest
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $previousFlags
    if ($null -ne $workspace) {
        $target = [IO.Path]::GetFullPath($workspace.FullName)
        $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
        if (!$target.StartsWith($tempRoot, [StringComparison]::OrdinalIgnoreCase) -or $workspace.Name -notlike 'zanryo-package-*') { throw 'Unexpected cleanup target' }
        Remove-Item -LiteralPath $target -Recurse -Force
    }
    Pop-Location
}
