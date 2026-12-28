[CmdletBinding()]
param([string[]]$Packs = @('en-ru-uk', 'uz'), [string]$SourceDirectory)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'models'
$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'models.json') -Raw | ConvertFrom-Json
New-Item -ItemType Directory -Path $target -Force | Out-Null
foreach ($pack in (@('silero_vad') + $Packs | Select-Object -Unique)) {
    $entry = $manifest | Where-Object { $_.id -ceq $pack } | Select-Object -First 1
    if (-not $entry) { throw "Unknown model pack '$pack'. See scripts/models.json." }
    $dest = Join-Path $target $entry.file
    $temp = Join-Path $target ([IO.Path]::GetRandomFileName())
    try {
        if ($SourceDirectory) {
            Copy-Item -LiteralPath (Join-Path $SourceDirectory $entry.file) -Destination $temp
        } else {
            Invoke-WebRequest -Uri $entry.url -OutFile $temp -TimeoutSec 120
        }
        if ((Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash -ne $entry.sha256) {
            throw "Verification failed for $pack. The existing model was not replaced."
        }
        Move-Item -LiteralPath $temp -Destination $dest -Force
        Write-Output "Ready  $($entry.file)"
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
    }
}
