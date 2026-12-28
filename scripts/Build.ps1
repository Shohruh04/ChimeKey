#Requires -Version 7.2
[CmdletBinding()]
param(
    [switch]$Test, [switch]$Preview, [switch]$Package,
    [ValidatePattern('^[A-Fa-f0-9]{40}$')][string]$CertificateThumbprint
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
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
    # Keep local source and dependency paths out of release diagnostics.
    $flags = if ($originalFlags) { $originalFlags } else { ($env:RUSTFLAGS -split ' ' | Where-Object { $_ }) -join [char]31 }
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $env:CARGO_ENCODED_RUSTFLAGS = (@($flags, "--remap-path-prefix=$root=.", "--remap-path-prefix=$cargoHome=cargo") | Where-Object { $_ }) -join [char]31
    New-Item -ItemType Directory -Path $env:TMP -Force | Out-Null
    function Invoke-ChimeKeyCargo {
        & cargo.exe @args
        if ($LASTEXITCODE -ne 0) { throw "Cargo failed ($LASTEXITCODE)." }
    }
    function Set-ChimeKeySignature([string]$Path) {
        if (-not $CertificateThumbprint) { return }
        $cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$CertificateThumbprint"
        $result = Set-AuthenticodeSignature -LiteralPath $Path -Certificate $cert -HashAlgorithm SHA256 -TimestampServer 'http://timestamp.digicert.com'
        if ($result.Status -ne 'Valid') { throw "Windows signature failed for $Path. $($result.StatusMessage)" }
    }
    if ($CertificateThumbprint -and -not $Package) { throw 'Use -Package when signing.' }
    if ($Test) {
        Invoke-ChimeKeyCargo fmt -p chimekey -p chimekey-setup --check
        Invoke-ChimeKeyCargo clippy --workspace --release --locked --all-targets --no-deps '--' -D warnings
        Invoke-ChimeKeyCargo test --workspace --locked --release
    }
    if ($Preview) { Invoke-ChimeKeyCargo test -p chimekey --features preview --locked --release render_readme '--' --ignored }
    Invoke-ChimeKeyCargo build -p chimekey --release --locked
    if ($Package) {
        $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
        $releaseDir = Join-Path $targetDir 'release'
        $dir = Join-Path $root 'dist'
        New-Item -Path $dir -ItemType Directory -Force | Out-Null
        $archive = Join-Path $dir 'ChimeKey-Windows-x64.zip'
        $manifest = Get-Content scripts/models.json -Raw | ConvertFrom-Json
        $packs = @($manifest | Where-Object { Test-Path -LiteralPath (Join-Path 'models' $_.file) })
        if ($packs.Count -lt 2 -or 'silero_vad' -notin $packs.id) { throw 'Install language packs first.' }
        $staging = Join-Path $root 'target\setup'
        New-Item -ItemType Directory -Path $staging -Force | Out-Null
        $app = Join-Path $staging 'ChimeKey.exe'
        $uninstaller = Join-Path $staging 'Uninstall.exe'
        $setup = Join-Path $dir 'ChimeKey-Setup.exe'
        Copy-Item -LiteralPath (Join-Path $releaseDir 'chimekey.exe') -Destination $app -Force
        Invoke-ChimeKeyCargo build --release --locked -p chimekey-setup
        $stub = Get-Item -LiteralPath (Join-Path $releaseDir 'chimekey-setup.exe')
        if ($stub.VersionInfo.OriginalFilename -ne 'Uninstall.exe') { throw 'Expected the uninstaller build.' }
        Copy-Item -LiteralPath $stub.FullName -Destination $uninstaller -Force
        Set-ChimeKeySignature $app
        Set-ChimeKeySignature $uninstaller
        if ($Preview) {
            Invoke-ChimeKeyCargo test --release --locked -p chimekey-setup --features 'bundle,preview' render_setup '--' --ignored
        }
        if ($Test) {
            Invoke-ChimeKeyCargo clippy --release --locked -p chimekey-setup --all-targets --features bundle --no-deps '--' -D warnings
            Invoke-ChimeKeyCargo test --release --locked -p chimekey-setup --features bundle
        }
        Invoke-ChimeKeyCargo build --release --locked -p chimekey-setup --features bundle
        $bundle = Get-Item -LiteralPath (Join-Path $releaseDir 'chimekey-setup.exe')
        if ($bundle.VersionInfo.OriginalFilename -ne 'ChimeKey-Setup.exe') { throw 'Expected setup with a payload.' }
        Copy-Item -LiteralPath $bundle.FullName -Destination $setup -Force
        Set-ChimeKeySignature $setup
        if (-not $CertificateThumbprint) { Write-Warning 'Executables have no Windows publisher signature.' }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $handle = [IO.File]::Open($archive,[IO.FileMode]::Create)
        try {
            $zip = [IO.Compression.ZipArchive]::new($handle, [IO.Compression.ZipArchiveMode]::Create)
            try {
                function Add-ChimeKeyFile([string]$Source,[string]$Name) {
                    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $root $Source), $Name) | Out-Null
                }
                Add-ChimeKeyFile 'target\setup\ChimeKey.exe' 'ChimeKey.exe'
                Add-ChimeKeyFile 'assets\chimekey.svg' 'assets/chimekey.svg'
                Add-ChimeKeyFile 'README.md' 'README.md'
                Add-ChimeKeyFile 'LICENSE' 'LICENSE'
                Add-ChimeKeyFile 'vendor\tinyasr\LICENSE' 'licenses/TinyASR-GPL.txt'
                Add-ChimeKeyFile 'licenses\Silero-VAD-MIT.txt' 'licenses/Silero-VAD-MIT.txt'
                Add-ChimeKeyFile 'licenses\Apache-2.0.txt' 'licenses/Apache-2.0.txt'
                Add-ChimeKeyFile 'THIRD_PARTY.md' 'THIRD_PARTY.md'
                Add-ChimeKeyFile 'docs\chimekey.png' 'docs/chimekey.png'
                Add-ChimeKeyFile 'docs\setup.png' 'docs/setup.png'
                Add-ChimeKeyFile 'docs\uninstall.png' 'docs/uninstall.png'
                Add-ChimeKeyFile 'PLAN.md' 'PLAN.md'
                foreach ($pack in $packs) {
                    $file = Join-Path $root "models\$($pack.file)"
                    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash -ne $pack.sha256) { throw "Unexpected file for $($pack.id)" }
                    Add-ChimeKeyFile "models\$($pack.file)" "models/$($pack.file)"
                }
            } finally { $zip.Dispose() }
        } finally { $handle.Dispose() }
        foreach ($path in @($setup, $archive)) {
            $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
            "$hash  $([IO.Path]::GetFileName($path))" | Set-Content -LiteralPath "$path.sha256" -Encoding ascii
            Get-Item -LiteralPath $path | Select-Object Name, Length
        }
    }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
    Pop-Location
}
