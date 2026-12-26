<#
.SYNOPSIS
    Compare single-core release CLI throughput on one deterministic decimal GB.
    Optional -Bandizip is an additional reference, never labeled as 7-Zip.
#>
[CmdletBinding()]
param(
    [ValidateRange(1,1000)][int]$SizeMB = 1000,
    [ValidateRange(1,10)][int]$Runs = 3,
    [string]$SevenZip,
    [string]$Bandizip
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$cli = (Get-Item -LiteralPath (Join-Path $root 'target/release/ac-cli.exe')).FullName
$work = Join-Path $root ('.tmp/codecs-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
Write-Output "Workspace $work"
Add-Type -AssemblyName System.IO.Compression.FileSystem
$tools = [ordered]@{ArchiveKit=$cli}
if (!$SevenZip) {
    $SevenZip = (Get-Command 7z.exe -ErrorAction SilentlyContinue).Source
    $defaultPath = Join-Path $env:ProgramFiles '7-Zip/7z.exe'
    if (!$SevenZip -and (Test-Path -LiteralPath $defaultPath)) { $SevenZip = $defaultPath }
}
if ($SevenZip) { $tools['7-Zip'] = (Get-Item -LiteralPath $SevenZip).FullName }
else { Write-Output '7-Zip unavailable, comparison pending' }
if ($Bandizip) { $tools['Bandizip'] = (Get-Item -LiteralPath $Bandizip).FullName }

function Measure-Codec([string]$Exe, [string[]]$Arguments) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    & $Exe @Arguments | Out-Null
    $timer.Stop()
    if ($LASTEXITCODE -ne 0) { throw "$Exe $Arguments failed ($LASTEXITCODE)" }
    return $timer.Elapsed.TotalSeconds
}

function Test-CodecZip([string]$Path) {
    $archive = [IO.Compression.ZipFile]::OpenRead((Join-Path $work $Path))
    try {
        if ($archive.Entries.Count -ne 1) { throw "Unexpected entry count in $Path" }
        $stream = $archive.GetEntry('sample.bin').Open()
        try { return (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
        finally { $stream.Dispose() }
    } finally { $archive.Dispose() }
}

# Pin the parent before process creation so even short-lived children inherit it.
$process = [Diagnostics.Process]::GetCurrentProcess()
$previous = $process.ProcessorAffinity
$mask = $previous.ToInt64() -band (-$previous.ToInt64())
Push-Location -LiteralPath $work
try {
    $process.ProcessorAffinity = [intptr]$mask
    $process.Refresh()
    if ($process.ProcessorAffinity.ToInt64() -ne $mask) { throw 'Failed to set CPU affinity' }
    $buffer = New-Object byte[] 1000000
    $random = New-Object System.Random(42)
    $noise = New-Object byte[] 125000
    $line = [Text.Encoding]::ASCII.GetBytes("2026-12-18 INFO ArchiveKit processing sample data with repeated records and binary fields.`n")
    for ($i = $noise.Length; $i -lt $buffer.Length; $i += $line.Length) {
        [Array]::Copy($line, 0, $buffer, $i, [Math]::Min($line.Length, $buffer.Length - $i))
    }
    $sample = [IO.File]::Create((Join-Path $work 'sample.bin'))
    try {
        for ($i = 0; $i -lt $SizeMB; $i++) {
            $random.NextBytes($noise)
            $noise.CopyTo($buffer, 0)
            $sample.Write($buffer, 0, $buffer.Length)
        }
    } finally { $sample.Dispose() }
    $expected = (Get-FileHash -LiteralPath 'sample.bin' -Algorithm SHA256).Hash
    Write-Output "Input $SizeMB MB SHA256 $expected affinity $mask"
    foreach ($ext in 'zip','7z') {
        $level = if ($ext -eq 'zip') { 'normal' } else { 'fast' }
        $null = Measure-Codec $cli @('create',"input.$ext",'sample.bin','--level',$level)
        Write-Output "input.$ext $((Get-Item input.$ext).Length) bytes"
    }
    for ($run = 1; $run -le $Runs; $run++) {
        foreach ($task in 'zip-create','zip-extract','7z-extract') {
            $ext = $task.Split('-')[0]
            $create = $task -eq 'zip-create'
            $names = @($tools.Keys)
            for ($i = 0; $i -lt $names.Count; $i++) {
                $name = $names[($i + $run - 1) % $names.Count]
                $out = "$run-$name-$task"
                $file = if ($create) { "$out.zip" } else { "$out/sample.bin" }
                if ($create) {
                    $arguments = switch ($name) {
                        ArchiveKit { 'create',$file,'sample.bin','--level','normal' }
                        '7-Zip' { 'a','-tzip','-mx=5','-mmt=1',$file,'sample.bin' }
                        Bandizip { 'c','-fmt:zip','-l:5','-y',$file,'sample.bin' }
                    }
                } else {
                    New-Item -ItemType Directory -Path $out | Out-Null
                    $arguments = switch ($name) {
                        ArchiveKit { 'extract',"input.$ext",$out,'--into-folder','never' }
                        '7-Zip' { 'x','-mmt=1','-y',"-o$out","input.$ext" }
                        Bandizip { 'x','-y',"-o:$out","input.$ext" }
                    }
                }
                $seconds = Measure-Codec $tools[$name] $arguments
                $hash = if ($create) { Test-CodecZip $file } else { (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash }
                if ($hash -ne $expected) { throw "Incorrect result $file" }
                $row = [pscustomobject]@{
                    Run=$run; Tool=$name; Task=$task; MB=$SizeMB; Seconds=$seconds
                    MBps=[Math]::Round($SizeMB / $seconds, 2); OutputBytes=(Get-Item -LiteralPath $file).Length
                    SHA256=$hash; Affinity=$mask
                }
                $row | Export-Csv -LiteralPath 'results.csv' -Append -NoTypeInformation
                Write-Output "$run $name $task SHA256 OK $($row.MBps) MB/s $($row.OutputBytes) bytes"
                Remove-Item -LiteralPath $file
            }
        }
    }
    Remove-Item -LiteralPath 'sample.bin','input.zip','input.7z'
} finally {
    Pop-Location
    $process.ProcessorAffinity = $previous
}
