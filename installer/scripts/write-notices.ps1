# Retain upstream license/notice files from the locked build inputs. Includes build
# dependencies and frontend tools too; this is intentionally a conservative superset.
# Only the dependencies of the target platform are listed (Windows or Linux).
param(
    [Parameter(Mandatory)][string]$Destination,
    [ValidateSet('windows', 'linux')][string]$Platform = 'windows'
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
$triple = @{ windows = 'x86_64-pc-windows-msvc'; linux = 'x86_64-unknown-linux-gnu' }[$Platform]
$label = @{ windows = 'Windows'; linux = 'Linux' }[$Platform]
$text = [Text.StringBuilder]::new()
[void]$text.AppendLine("Zanryo $label distribution: upstream licenses and notices (third-party rights retained).")
$seen = @{}
$fallback = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../notices/upstream.json') -Raw -Encoding utf8 | ConvertFrom-Json
foreach ($manifest in @('app/src-tauri/Cargo.toml', 'installer/Cargo.toml')) {
    $metadata = cargo metadata --locked --filter-platform $triple --manifest-path (Join-Path $repo $manifest) --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw "cargo metadata failed: $manifest" }
    $ids = @{}
    foreach ($node in $metadata.resolve.nodes) { $ids[$node.id] = $true }
    foreach ($pkg in ($metadata.packages | Sort-Object id)) {
        if (!$ids.ContainsKey($pkg.id) -or !$pkg.source -or $seen.ContainsKey($pkg.id)) { continue }
        $seen[$pkg.id] = $true
        [void]$text.AppendLine("`n=== Rust: $($pkg.name) $($pkg.version) [$($pkg.license)] ===")
        [void]$text.AppendLine("Source: $($pkg.repository)")
        $root = Split-Path $pkg.manifest_path
        $files = @(Get-ChildItem -LiteralPath $root -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT)([._-]|$)' })
        if ($pkg.license_file) { $files += Get-Item -LiteralPath (Join-Path $root $pkg.license_file) }
        if (!$files.Count) {
            $id = "$($pkg.name)@$($pkg.version)"
            $notice = $fallback.PSObject.Properties[$id]
            if (!$notice) { throw "No license notice for $id; review before distribution" }
            [void]$text.AppendLine("Notice source: $($notice.Value.source)")
            [void]$text.AppendLine($notice.Value.text)
        }
        foreach ($file in ($files | Sort-Object FullName -Unique)) {
            [void]$text.AppendLine("--- $($file.Name) ---")
            [void]$text.AppendLine([IO.File]::ReadAllText($file.FullName))
        }
    }
}
foreach ($file in (Get-ChildItem -LiteralPath (Join-Path $repo 'app/node_modules') -Recurse -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT)([._-]|$)' } | Sort-Object FullName)) {
    [void]$text.AppendLine("`n=== Frontend: $($file.FullName.Substring((Join-Path $repo 'app/node_modules').Length + 1)) ===")
    [void]$text.AppendLine([IO.File]::ReadAllText($file.FullName))
}
[IO.File]::WriteAllText([IO.Path]::GetFullPath($Destination), $text.ToString(), [Text.UTF8Encoding]::new($false))
