<#
.SYNOPSIS
    Streaming / memory-footprint check for TAR.GZ extraction (M2c).
.DESCRIPTION
    Builds a SizeMiB-mibibyte tar.gz, extracts it with ac-cli and samples the
    child process working set. The engine must stream (256 KiB buffers), so the
    peak working-set increase over the process start must stay under LimitMiB.
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-tar-streaming.ps1
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-tar-streaming.ps1 -SizeMiB 2048 -LimitMiB 100
#>
[CmdletBinding()]
param(
    [string]$Root = '',
    [string]$Work = '',
    [int]$SizeMiB = 1024,
    [int]$LimitMiB = 100,
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Split-Path -Parent $PSScriptRoot }
if (-not $Work) { $Work = Join-Path $Root '.tmp\streaming' }
$Cli = Join-Path $Root 'target\debug\ac-cli.exe'
$Culture = [System.Globalization.CultureInfo]::InvariantCulture

if (-not $SkipBuild) {
    Push-Location $Root
    try {
        & cargo build -q -p ac-cli 2>&1 | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    } finally { Pop-Location }
}
if (-not (Test-Path -LiteralPath $Cli)) { throw ("ac-cli not found: " + $Cli) }

if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Work | Out-Null

$payload = Join-Path $Work 'payload.bin'
$archive = Join-Path $Work 'stream.tar.gz'
$out = Join-Path $Work 'out'

Write-Host ("[stream] writing " + $SizeMiB + " MiB fixture") -ForegroundColor Cyan
$total = [int64]$SizeMiB * 1MB
$chunk = New-Object byte[] (8 * 1MB)
$stream = [IO.File]::Create($payload)
try {
    $written = [int64]0
    while ($written -lt $total) {
        $n = [int][Math]::Min([int64]$chunk.Length, $total - $written)
        $stream.Write($chunk, 0, $n)
        $written += $n
    }
} finally { $stream.Dispose() }

function Invoke-Measured([string]$Label, [string]$Exe, [string[]]$Arguments) {
    $process = Start-Process -FilePath $Exe -ArgumentList $Arguments -PassThru -WindowStyle Hidden
    Start-Sleep -Milliseconds 60
    $startWs = [int64]0
    $peakWs = [int64]0
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    while (-not $process.HasExited) {
        try {
            $process.Refresh()
            $ws = [int64]$process.WorkingSet64
            if ($startWs -eq 0) { $startWs = $ws }
            if ($ws -gt $peakWs) { $peakWs = $ws }
        } catch { }
        Start-Sleep -Milliseconds 40
    }
    $watch.Stop()
    $process.WaitForExit()
    return [pscustomobject]@{
        Label    = $Label
        ExitCode = $process.ExitCode
        Seconds  = $watch.Elapsed.TotalSeconds
        StartWs  = $startWs
        PeakWs   = $peakWs
        DeltaMiB = [Math]::Round(($peakWs - $startWs) / 1MB, 1)
    }
}

Write-Host '[stream] compress (tar.gz, level fast)' -ForegroundColor Cyan
$create = Invoke-Measured 'create' $Cli @('create', $archive, $payload, '--format', 'tar.gz', '--level', 'fast')
if ($create.ExitCode -ne 0) { throw ("create exited " + $create.ExitCode) }
$archiveLen = (Get-Item -LiteralPath $archive).Length
$compressMiBs = [Math]::Round(($total / 1MB) / [Math]::Max($create.Seconds, 0.001), 1)
Write-Host ("  archive " + $archiveLen + " bytes, " + $compressMiBs + " MiB/s, peak WS " + [Math]::Round($create.PeakWs / 1MB, 1) + " MiB") -ForegroundColor DarkGray

Write-Host '[stream] extract with working-set sampling' -ForegroundColor Cyan
$extract = Invoke-Measured 'extract' $Cli @('extract', $archive, $out, '--into-folder', 'never')
if ($extract.ExitCode -ne 0) { throw ("extract exited " + $extract.ExitCode) }

$extractedLen = (Get-Item -LiteralPath (Join-Path $out 'payload.bin')).Length
$extractMiBs = [Math]::Round(($total / 1MB) / [Math]::Max($extract.Seconds, 0.001), 1)
Write-Host ("  payload " + $extractedLen + " bytes, " + $extractMiBs + " MiB/s") -ForegroundColor DarkGray
Write-Host ("  start WS " + [Math]::Round($extract.StartWs / 1MB, 1) + " MiB, peak WS " + [Math]::Round($extract.PeakWs / 1MB, 1) + " MiB, delta " + $extract.DeltaMiB + " MiB") -ForegroundColor DarkGray

$failures = 0
if ($extractedLen -ne $total) {
    Write-Host 'FAIL: extracted size differs from the fixture' -ForegroundColor Red
    $failures++
}
if ($extract.DeltaMiB -ge $LimitMiB) {
    Write-Host ("FAIL: working-set delta " + $extract.DeltaMiB + " MiB >= " + $LimitMiB + " MiB") -ForegroundColor Red
    $failures++
}

Remove-Item -LiteralPath $payload -Force
Remove-Item -LiteralPath $out -Recurse -Force
Remove-Item -LiteralPath $archive -Force

Write-Host ''
if ($failures -eq 0) {
    Write-Host ("STREAMING CHECK: PASS (peak delta " + $extract.DeltaMiB + " MiB < " + $LimitMiB + " MiB for " + $SizeMiB + " MiB payload)") -ForegroundColor Green
    exit 0
}
Write-Host ("STREAMING CHECK: FAIL (" + $failures + ")") -ForegroundColor Red
exit 1