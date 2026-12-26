<#
.SYNOPSIS
    Verify the quick Explorer commands against a release or installed desktop.
    Without -Run only prepare the fixtures. Does not drive Explorer itself.
#>
[CmdletBinding()]
param([string]$Desktop, [switch]$Run)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$cli = Join-Path $root 'target/release/ac-cli.exe'
if (!$Desktop) { $Desktop = Join-Path $root 'target/release/archivekit-desktop.exe' }
if ($Run -and (Get-Process -Name 'archivekit-desktop' -ErrorAction SilentlyContinue)) {
    throw 'Close ArchiveKit before testing shell actions.'
}
$work = Join-Path $root ('.tmp\右键 test ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
Write-Output "Workspace $work"

function Invoke-ShellAction([string]$Action, [string[]]$Paths) {
    # Reproduce Explorer's Document model: one process per selected path.
    $processes = foreach ($path in $Paths) {
        Start-Process -FilePath $Desktop -ArgumentList "--$Action `"$path`"" -WindowStyle Hidden -PassThru
    }
    foreach ($process in $processes) {
        if (!$process.WaitForExit(60000)) { throw "Timeout waiting for $Action (PID $($process.Id))" }
        if ($process.ExitCode -ne 0) { throw "$Action exited with $($process.ExitCode)" }
    }
}
function Assert-ExtractedTree([string]$Directory, [hashtable]$Expected) {
    $files = @(Get-ChildItem -LiteralPath $Directory -File -Recurse -Force)
    if ($files.Count -ne $Expected.Count) { throw "Incorrect file count in $Directory" }
    foreach ($file in $files) {
        $name = $file.FullName.Substring($Directory.Length + 1)
        if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne $Expected[$name]) {
            throw "Wrong path or contents: $($file.FullName)"
        }
    }
}
$source = Join-Path $work '子目录 data'
New-Item -ItemType Directory -Path $source | Out-Null
$sample = Join-Path $source 'sample file.txt'
[IO.File]::WriteAllText($sample, "ArchiveKit shell test`n")
$hash = (Get-FileHash -LiteralPath $sample).Hash
$rar = @{
    'binary.bin' = 'c8f5d0341d54d951a71b136e6e2afcb14d11ed8489a7ae126a8fee0df6ecf193'
    'dir\note.txt' = '9ec9a462e22b4a21ef95939243dd56cb186542f92639d045d7c9e94658f9dfe4'
    'empty.txt' = 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855'
    'hello.txt' = 'e632c38ff8faa698f3fdb1941254abd075fdfc8467cc7e85290e2fe199c386a8'
}
$extensions = 'zip','7z','rar','tar','gz','tgz','tar.gz'
foreach ($ext in $extensions) {
    $archive = Join-Path $work "样本 1.$ext"
    if ($ext -eq 'rar') {
        Copy-Item -LiteralPath (Join-Path $root 'tests/fixtures/rar/rar5.rar') -Destination $archive
    } else {
        $inputPath = if ($ext -eq 'gz') { $sample } else { $source }
        $format = if ($ext -eq 'tgz') { 'tar.gz' } else { $ext }
        & $cli create $archive $inputPath --format $format --level fast | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Failed to prepare $ext" }
    }
}
if (!$Run) { Write-Output 'SHELL FIXTURES PASSED'; return }
foreach ($ext in $extensions) {
    foreach ($action in 'extract-here','extract-folder') {
        $dir = Join-Path $work "$ext $action"
        New-Item -ItemType Directory -Path $dir | Out-Null
        $archive = Join-Path $dir "样本 1.$ext"
        Copy-Item -LiteralPath (Join-Path $work "样本 1.$ext") -Destination $archive
        Invoke-ShellAction $action $archive
        $out = Join-Path $dir '样本 1'
        if ($ext -eq 'rar') {
            Assert-ExtractedTree $out $rar
        } elseif ($ext -eq 'gz') {
            Assert-ExtractedTree $out @{'sample file.txt' = $hash}
        } elseif ($action -eq 'extract-here') {
            Assert-ExtractedTree (Join-Path $dir '子目录 data') @{'sample file.txt' = $hash}
        } else {
            Assert-ExtractedTree $out @{'子目录 data\sample file.txt' = $hash}
        }
        if (@(Get-ChildItem -LiteralPath $dir -Force).Count -ne 2) { throw "Unexpected output in $dir" }
        Write-Output "$ext $action SHA256 OK"
    }
}
foreach ($ext in 'zip','7z') {
    $action = if ($ext -eq 'zip') { 'compress-quick' } else { 'compress-quick-7z' }
    foreach ($count in 2,15) {
        $dir = Join-Path $work "$ext $count files"
        New-Item -ItemType Directory -Path $dir | Out-Null
        $expected = @{}
        $paths = foreach ($i in 1..$count) {
            $name = "文件 $i.txt"
            $path = Join-Path $dir $name
            [IO.File]::WriteAllText($path, "payload $i")
            $expected[$name] = (Get-FileHash -LiteralPath $path).Hash
            $path
        }
        Invoke-ShellAction $action $paths
        $archives = @(Get-ChildItem -LiteralPath $dir -File -Filter "*.$ext")
        if ($archives.Count -ne 1) { throw "Expected one $ext for $count files, got $($archives.Count)" }
        $out = Join-Path $dir 'check'
        & $cli extract $archives[0].FullName $out --into-folder never | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Cannot read $ext" }
        Assert-ExtractedTree $out $expected
        Write-Output "$ext $count selections -> 1 archive SHA256 OK"
    }
}
Write-Output 'M7C SHELL ACTIONS PASSED'
