<#
.SYNOPSIS
    External-interop check for the TAR / TAR.GZ / GZ writer (M2c).
.DESCRIPTION
    Reads the archives created by ac-cli back with four independent readers:
      * Python standard library (tarfile / gzip) - byte-level SHA-256 compare
      * bsdtar (C:\Windows\System32\tar.exe, libarchive) - listing + extraction
      * WinRAR (if installed) - extraction + SHA-256 compare
    The machine has no 7-Zip, so WinRAR + libarchive + Python stand in for it.
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-tar-write.ps1
#>
[CmdletBinding()]
param(
    [string]$Root = '',
    [string]$Work = '',
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Split-Path -Parent $PSScriptRoot }
if (-not $Work) { $Work = Join-Path $Root '.tmp\verify-tar' }
$script:Failures = 0

function Fail([string]$Message) {
    Write-Host ("  FAIL: " + $Message) -ForegroundColor Red
    $script:Failures++
}
function Ok([string]$Message) {
    Write-Host ("  ok: " + $Message) -ForegroundColor DarkGreen
}
function Assert-Exit([int]$Code, [string]$Label) {
    if ($Code -ne 0) { throw ("{0} exited {1}" -f $Label, $Code) }
}

$Cli = Join-Path $Root 'target\debug\ac-cli.exe'
$PythonVerify = Join-Path $PSScriptRoot 'verify-tar-write.py'
if (-not $SkipBuild) {
    Push-Location $Root
    try {
        & cargo build -q -p ac-cli 2>&1 | Out-Host
        Assert-Exit $LASTEXITCODE 'cargo build'
    } finally { Pop-Location }
}
if (-not (Test-Path -LiteralPath $Cli)) { throw ("ac-cli not found: " + $Cli) }

if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Work | Out-Null

$fixture = Join-Path $Work 'fixture'
$payload = Join-Path $fixture 'payload'
New-Item -ItemType Directory -Force -Path (Join-Path $payload 'nested') | Out-Null
[IO.File]::WriteAllText((Join-Path $payload 'hello.txt'), "hello interop`n")
[IO.File]::WriteAllText((Join-Path $payload 'nested\中文.txt'), "unicode payload`n")
$blob = New-Object byte[] (512 * 1024)
[System.Random]::new(7).NextBytes($blob)
[IO.File]::WriteAllBytes((Join-Path $payload 'nested\blob.bin'), $blob)

$targz = Join-Path $Work 'out.tar.gz'
$tar = Join-Path $Work 'out.tar'
$gz = Join-Path $Work 'hello.txt.gz'

& $Cli create $targz $payload --format tar.gz 2>&1 | Out-Null
Assert-Exit $LASTEXITCODE 'create tar.gz'
& $Cli create $tar $payload --format tar 2>&1 | Out-Null
Assert-Exit $LASTEXITCODE 'create tar'
& $Cli create $gz (Join-Path $payload 'hello.txt') --format gz 2>&1 | Out-Null
Assert-Exit $LASTEXITCODE 'create gz'

function Get-TreeFiles([string]$Dir) {
    $map = @{}
    Get-ChildItem -LiteralPath $Dir -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($Dir.Length).TrimStart('\', '/')
        $map[$rel] = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
    }
    return $map
}

Write-Host '[verify] python tarfile / gzip (independent implementation)' -ForegroundColor Cyan
foreach ($archive in @($targz, $tar)) {
    & python $PythonVerify --tar $archive --root $fixture
    if ($LASTEXITCODE -ne 0) { Fail ("python tarfile: " + $archive) } else { Ok ("python tarfile: " + (Split-Path -Leaf $archive)) }
}
& python $PythonVerify --gz $gz --name 'hello.txt' --root (Join-Path $fixture 'payload')
if ($LASTEXITCODE -ne 0) { Fail 'python gzip' } else { Ok 'python gzip: hello.txt.gz' }

Write-Host '[verify] bsdtar (libarchive)' -ForegroundColor Cyan
foreach ($archive in @($targz, $tar)) {
    $listing = & tar.exe -tf $archive
    if ($LASTEXITCODE -ne 0) { Fail ("bsdtar listing: " + $archive); continue }
    $joined = $listing -join "`n"
    foreach ($needle in @('payload/hello.txt', 'payload/nested/blob.bin')) {
        if ($joined -notmatch [regex]::Escape($needle)) { Fail ("bsdtar listing misses " + $needle) }
    }
    $dest = Join-Path $Work ("bsdtar-" + (Split-Path -Leaf $archive).Replace('.', '_'))
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    & tar.exe -xf $archive -C $dest
    if ($LASTEXITCODE -ne 0) { Fail ("bsdtar extract: " + $archive); continue }
    $expected = Get-TreeFiles $payload
    $actual = Get-TreeFiles (Join-Path $dest 'payload')
    $bad = 0
    # bsdtar on a non-UTF-8 Windows console mangles non-ASCII names on disk
    # (it re-encodes to the ANSI code page); the tarfile check above already
    # proves the stored UTF-8 bytes are correct, so only ASCII names are
    # compared here.
    $checked = 0
    foreach ($key in $expected.Keys) {
        $isAscii = ($key.ToCharArray() | Where-Object { [int]$_ -gt 127 }).Count -eq 0
        if (-not $isAscii) { continue }
        $checked++
        if (-not $actual.ContainsKey($key) -or $actual[$key] -ne $expected[$key]) { $bad++ }
    }
    if ($bad -ne 0) { Fail ("bsdtar extract: " + $bad + " mismatching files") } elseif ($checked -eq 0) { Fail 'bsdtar extract: nothing compared' } else { Ok ("bsdtar: " + (Split-Path -Leaf $archive) + " identical (" + $checked + " ASCII files; Unicode names covered by tarfile)") }
}
# A bare .gz is not an archive: bsdtar only gunzips tar streams, so the
# single-file gzip is verified by python/gzip and WinRAR below.

$winrar = 'C:\Program Files\WinRAR\WinRAR.exe'
if (Test-Path -LiteralPath $winrar) {
    Write-Host '[verify] WinRAR (third-party engine)' -ForegroundColor Cyan
    $dest = Join-Path $Work 'winrar'
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    & $winrar x -y -ibck $targz ($dest + '\') | Out-Null
    $gzDest = Join-Path $Work 'winrar-gz'
    New-Item -ItemType Directory -Force -Path $gzDest | Out-Null
    & $winrar x -y -ibck $gz ($gzDest + '\') | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail ("WinRAR gz exited " + $LASTEXITCODE) } else { Ok 'WinRAR: hello.txt.gz extracted' }
    if ($LASTEXITCODE -ne 0) {
        Fail ("WinRAR exited " + $LASTEXITCODE)
    } else {
        $expected = Get-TreeFiles $payload
        $actual = Get-TreeFiles (Join-Path $dest 'payload')
        $bad = 0
        foreach ($key in $expected.Keys) {
            if (-not $actual.ContainsKey($key) -or $actual[$key] -ne $expected[$key]) { $bad++ }
        }
        if ($bad -ne 0) { Fail ("WinRAR: " + $bad + " mismatching files") } else { Ok ('WinRAR: out.tar.gz identical') }
    }
} else {
    Write-Host '  (WinRAR not installed, skipped)' -ForegroundColor Yellow
}

Write-Host ''
if ($script:Failures -eq 0) {
    Write-Host 'TAR WRITE VERIFY: PASS' -ForegroundColor Green
    exit 0
}
Write-Host ("TAR WRITE VERIFY: FAIL (" + $script:Failures + ")") -ForegroundColor Red
exit 1