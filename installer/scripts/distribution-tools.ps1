# Shared by the release build and the parallel Windows CI jobs.
function Build-ZanryoInstaller {
    param([Parameter(Mandatory)][string]$Destination)

    $manifestPath = Join-Path $PSScriptRoot '../Cargo.toml'
    $previousFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
    try {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
        cargo build --manifest-path $manifestPath --release --locked --target x86_64-pc-windows-msvc
        if ($LASTEXITCODE) { throw 'GPUI build failed' }
        $metadata = cargo metadata --manifest-path $manifestPath --format-version 1 --no-deps | ConvertFrom-Json
        if ($LASTEXITCODE) { throw 'cargo metadata failed' }
        Copy-Item -LiteralPath (Join-Path $metadata.target_directory 'x86_64-pc-windows-msvc/release/zanryo-installer.exe') -Destination $Destination
    } finally {
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $previousFlags
    }
}

function Test-ZanryoDistribution {
    param([Parameter(Mandatory)][string]$Directory)

    $archive = @(Get-ChildItem -LiteralPath $Directory -Filter 'Zanryo-*-windows-x64.zip' -File)
    if ($archive.Count -ne 1) { throw 'Expected exactly one Desktop ZIP' }
    $manifestPath = (Resolve-Path -LiteralPath (Join-Path $Directory 'zanryo-release.json')).Path
    $installer = (Resolve-Path -LiteralPath (Join-Path $Directory 'Zanryo-Installer.exe')).Path

    # The built installer checks the manifest rules and the actual ZIP before signing.
    $info = [Diagnostics.ProcessStartInfo]::new($installer)
    $info.ArgumentList.Add('--check-release')
    $info.ArgumentList.Add($manifestPath)
    $info.ArgumentList.Add($archive[0].FullName)
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($info)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        $process.WaitForExit()
        $report = $stdout.GetAwaiter().GetResult() + $stderr.GetAwaiter().GetResult()
        if ($process.ExitCode -ne 0) { throw "Installer refused the built manifest or ZIP: $report" }
        Write-Host $report.Trim()
    } finally {
        $process.Dispose()
    }
}

function Write-ZanryoChecksums {
    param([Parameter(Mandatory)][string]$Directory)

    Get-ChildItem -LiteralPath $Directory -File |
        Where-Object { $_.Name -notin @('zanryo-release.json', 'SHA256SUMS.txt') } |
        Sort-Object Name |
        ForEach-Object {
            "$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
        } | Set-Content -Encoding ascii -LiteralPath (Join-Path $Directory 'SHA256SUMS.txt')
}
