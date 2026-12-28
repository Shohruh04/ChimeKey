#Requires -Version 7.2
[CmdletBinding()]
param([switch]$Test, [switch]$Preview, [switch]$Package)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $localRust = Join-Path $root '.tools\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin'
    if (Test-Path -LiteralPath "$localRust\cargo.exe") {
        $env:RUSTUP_HOME = Join-Path $root '.tools\rustup'
        $env:CARGO_HOME = Join-Path $root '.tools\cargo'
        $env:PATH = "$localRust;$env:PATH"
    }
    $env:TMP = Join-Path $root 'target\build-temp'
    $env:TEMP = $env:TMP
    New-Item -ItemType Directory -Path $env:TMP -Force | Out-Null
    function Invoke-ChimeKeyCargo {
        & cargo.exe @args
        if ($LASTEXITCODE -ne 0) { throw "Cargo failed ($LASTEXITCODE)." }
    }
    if ($Test) {
        Invoke-ChimeKeyCargo fmt --check
        Invoke-ChimeKeyCargo clippy --locked --all-targets --no-deps '--' -D warnings
        Invoke-ChimeKeyCargo test --locked --release
    }
    if ($Preview) { Invoke-ChimeKeyCargo test --locked --release render_readme '--' --ignored }
    Invoke-ChimeKeyCargo build --release --locked
    if ($Package) {
        $dir = Join-Path $root 'dist'
        New-Item -Path $dir -ItemType Directory -Force | Out-Null
        $archive = Join-Path $dir 'ChimeKey-Windows-x64.zip'
        $manifest = Get-Content scripts/models.json -Raw | ConvertFrom-Json
        $packs = @($manifest | Where-Object { Test-Path -LiteralPath (Join-Path 'models' $_.file) })
        if ($packs.Count -lt 2 -or 'silero_vad' -notin $packs.id) { throw 'Install language packs first.' }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $handle = [IO.File]::Open($archive,[IO.FileMode]::Create)
        try {
            $zip = [IO.Compression.ZipArchive]::new($handle, [IO.Compression.ZipArchiveMode]::Create)
            try {
                function Add-ChimeKeyFile([string]$Source,[string]$Name) {
                    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $root $Source), $Name) | Out-Null
                }
                Add-ChimeKeyFile 'target\release\chimekey.exe' 'ChimeKey.exe'
                Add-ChimeKeyFile 'assets\chimekey.svg' 'assets/chimekey.svg'
                Add-ChimeKeyFile 'README.md' 'README.md'
                Add-ChimeKeyFile 'LICENSE' 'LICENSE'
                Add-ChimeKeyFile 'vendor\tinyasr\LICENSE' 'licenses/TinyASR-GPL.txt'
                Add-ChimeKeyFile 'licenses\Silero-VAD-MIT.txt' 'licenses/Silero-VAD-MIT.txt'
                Add-ChimeKeyFile 'THIRD_PARTY.md' 'THIRD_PARTY.md'
                Add-ChimeKeyFile 'docs\chimekey.png' 'docs/chimekey.png'
                Add-ChimeKeyFile 'PLAN.md' 'PLAN.md'
                foreach ($pack in $packs) {
                    $file = Join-Path $root "models\$($pack.file)"
                    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash -ne $pack.sha256) { throw "Unexpected file for $($pack.id)" }
                    Add-ChimeKeyFile "models\$($pack.file)" "models/$($pack.file)"
                }
            } finally { $zip.Dispose() }
        } finally { $handle.Dispose() }
        Get-Item -LiteralPath $archive | Select-Object Name, Length
    }
} finally { Pop-Location }
