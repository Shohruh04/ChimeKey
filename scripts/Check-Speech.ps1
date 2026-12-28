# Generate a synthetic local test fixture. Does not use a microphone or playback device.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$root = Split-Path -Parent $PSScriptRoot
$path = Join-Path $root 'target\check.pcm'
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $path) | Out-Null
$synth = [System.Speech.Synthesis.SpeechSynthesizer]::new()
try {
    $english = $synth.GetInstalledVoices() | Where-Object { $_.Enabled -and $_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq 'en' } | Select-Object -First 1
    if (-not $english) { throw "An English Windows speech voice is needed." }
    $synth.SelectVoice($english.VoiceInfo.Name)
    $stream = [IO.File]::Create($path)
    try {
        $format = [System.Speech.AudioFormat.SpeechAudioFormatInfo]::new(16000, 16, 1)
        $synth.SetOutputToAudioStream($stream, $format)
        $synth.Speak('The meeting starts tomorrow at nine in the morning.')
        $synth.SetOutputToNull()
    } finally { $stream.Dispose() }
} finally { $synth.Dispose() }
Write-Output 'Created target/check.pcm'
