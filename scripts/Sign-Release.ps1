#Requires -Version 7.2
[CmdletBinding()]
param([switch]$Initialize, [string]$Binary, [string]$Destination)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$publicFile = Join-Path $PSScriptRoot 'release-key.hex'
$signerDir = Join-Path $env:LOCALAPPDATA 'ChimeKey\Signing'
$privateFile = Join-Path $signerDir 'publisher.dpapi'
$scope = [Security.Cryptography.DataProtectionScope]::CurrentUser
$algorithm = [Security.Cryptography.ECDsa]::Create([Security.Cryptography.ECCurve+NamedCurves]::nistP256)
try {
    if ($Initialize) {
        if ((Test-Path -LiteralPath $publicFile) -or (Test-Path -LiteralPath $privateFile)) {
            throw 'A signing key already exists. Refusing to change the trust root.'
        }
        New-Item -Path $signerDir -ItemType Directory -Force | Out-Null
        $sealed = [Security.Cryptography.ProtectedData]::Protect($algorithm.ExportPkcs8PrivateKey(), $null, $scope)
        [IO.File]::WriteAllBytes($privateFile, $sealed)
        $point = $algorithm.ExportParameters($false).Q
        $encoded = [byte[]](@(4) + $point.X + $point.Y)
        [IO.File]::WriteAllText($publicFile, [Convert]::ToHexString($encoded))
        Write-Output 'Initialized the local publisher key and public verification key.'
        return
    }
    if (-not $Binary) { $Binary = Join-Path $root 'target\release\chimekey.exe' }
    if (-not $Destination) { $Destination = Join-Path $root 'dist' }
    if (-not (Test-Path -LiteralPath $privateFile)) { throw 'Signing requires the original Windows publisher profile.' }
    $raw = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($privateFile), $null, $scope)
    try {
        $length = 0
        $algorithm.ImportPkcs8PrivateKey($raw, [ref]$length)
    } finally { [Array]::Clear($raw,0,$raw.Length) }
    $point = $algorithm.ExportParameters($false).Q
    if ([Convert]::ToHexString([byte[]](@(4) + $point.X + $point.Y)) -cne [IO.File]::ReadAllText($publicFile).Trim()) {
        throw 'This publisher key does not match the repository public key.'
    }
    $line = Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([0-9]+\.[0-9]+\.[0-9]+)"$' | Select-Object -First 1
    if (-not $line) { throw 'Only a stable, three-part version may be signed.' }
    $version = $line.Matches[0].Groups[1].Value
    New-Item -Path $Destination -ItemType Directory -Force | Out-Null
    $asset = Join-Path $Destination "ChimeKey-$version-windows-x64.exe"
    Copy-Item -LiteralPath $Binary -Destination $asset
    $hash = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
    $payload = [Text.Encoding]::UTF8.GetBytes("ChimeKey/windows-x64/stable`n$version`n$hash`n")
    $signature = $algorithm.SignData($payload, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.DSASignatureFormat]::IeeeP1363FixedFieldConcatenation)
    $manifest = [ordered]@{version=$version; sha256=$hash; signature=[Convert]::ToHexString($signature)}
    $manifest | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $Destination 'latest.json') -Encoding utf8NoBOM
    Write-Output "Signed release manifest for ChimeKey $version."
} finally { $algorithm.Dispose() }
