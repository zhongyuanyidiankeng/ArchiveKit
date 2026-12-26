<#
.SYNOPSIS
    Measure process launch to a visible MiniProgress frame with progress.
.DESCRIPTION
    Uses an embedded-assets build. -PrepareOnly validates the fixture without a GUI.
    Each run uses a new workspace folder and leaves the sample and results there.
#>
[CmdletBinding()]
param(
    [ValidateRange(1, 20)][int]$Runs = 5,
    [ValidateSet('extract-here','extract-folder','compress-quick')][string]$Action = 'extract-here',
    [ValidateSet('debug','release')][string]$Profile = 'debug',
    [switch]$PrepareOnly
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "target\$Profile\archivekit-desktop.exe"
$work = Join-Path $root ('.tmp\mini-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
Write-Output "Workspace $work"
Add-Type -AssemblyName System.IO.Compression.FileSystem
$fixture = Join-Path $work 'sample data.bin'
$bytes = New-Object byte[] (4MB)
$random = New-Object System.Random(42)
$random.NextBytes($bytes)
[System.IO.File]::WriteAllBytes($fixture, $bytes)
$archive = Join-Path $work 'test.zip'
$zip = [IO.Compression.ZipFile]::Open($archive, 'Create')
try {
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $fixture, 'sample data.bin', 'NoCompression') | Out-Null
} finally {
    $zip.Dispose()
}
$expected = (Get-FileHash -LiteralPath $fixture -Algorithm SHA256).Hash
function Test-MiniArchive {
    param([string]$Path)
    $check = [IO.Compression.ZipFile]::OpenRead($Path)
    try {
        $file = $check.GetEntry('sample data.bin')
        $stream = $file.Open()
        try {
            if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $expected) { throw 'Archive content mismatch' }
        } finally { $stream.Dispose() }
    } finally { $check.Dispose() }
}
Test-MiniArchive -Path $archive
if ($PrepareOnly) {
    Write-Output "MINI FIXTURE PASSED ($expected)"
    return
}
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing $exe" }
$previous = $env:ARCHIVEKIT_BENCH_MINI
$measurements = @()
try {
    $env:ARCHIVEKIT_BENCH_MINI = '1'
    for ($i = 1; $i -le $Runs; $i++) {
        if (Get-Process -Name 'archivekit-desktop' -ErrorAction SilentlyContinue) {
            throw 'Close ArchiveKit before measuring a fresh process.'
        }
        $dir = Join-Path $work "run $i"
        New-Item -ItemType Directory -Path $dir | Out-Null
        $source = if ($Action -eq 'compress-quick') { $fixture } else { $archive }
        $path = Join-Path $dir (Split-Path -Leaf $source)
        Copy-Item -LiteralPath $source -Destination $path
        $arguments = @("--$Action", ('"' + $path + '"'))
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $process = Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Hidden -PassThru
        $frame = $null
        while (-not $process.HasExited -and $timer.ElapsedMilliseconds -lt 30000) {
            $process.Refresh()
            if ($process.MainWindowHandle -ne [IntPtr]::Zero -and $process.MainWindowTitle -eq 'ArchiveKit [mini-frame]') {
                $frame = $timer.ElapsedMilliseconds
                break
            }
            Start-Sleep -Milliseconds 10
        }
        if ($null -eq $frame) { throw 'No visible progress frame detected. Check the build, WebView2 and window visibility.' }
        if (-not $process.WaitForExit(60000)) { throw 'Window still open. Check autoCloseMini and the task result.' }
        if ($process.ExitCode -ne 0) { throw "ArchiveKit exited with $($process.ExitCode)" }
        if ($Action -eq 'compress-quick') {
            Test-MiniArchive -Path (Join-Path $dir 'sample data.zip')
        } elseif ((Get-FileHash -LiteralPath (Join-Path $dir 'test\sample data.bin') -Algorithm SHA256).Hash -ne $expected) {
            throw 'Extracted content mismatch'
        }
        $measurements += [pscustomobject]@{ run = $i; action = $Action; profile = $Profile; frameMs = $frame }
        Write-Output "Run $i $frame ms"
        $measurements | Export-Csv -LiteralPath (Join-Path $work 'timings.csv') -NoTypeInformation -Encoding UTF8
    }
} finally {
    $env:ARCHIVEKIT_BENCH_MINI = $previous
}
$sorted = @($measurements.frameMs | Sort-Object)
$median = ($sorted[[math]::Floor(($Runs - 1) / 2)] + $sorted[[math]::Floor($Runs / 2)]) / 2
Write-Output "Median $median ms over $Runs fresh processes"
