<#
.SYNOPSIS
    M2 end-to-end acceptance: fixture -> create -> list -> extract -> SHA-256 compare.
.DESCRIPTION
    Exercises the real ac-cli binary for every container the engine can write
    (zip, tar, tar.gz, gz), checks the round-trip byte-for-byte, checks the
    smart `--into-folder auto` layout and the synthetic benchmark.
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-m2.ps1
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-m2.ps1 -SkipBuild
#>
[CmdletBinding()]
param(
    [string]$Root = '',
    [string]$Work = '',
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Split-Path -Parent $PSScriptRoot }
$script:Failures = 0
$script:Checks = 0

function Fail([string]$Message) {
    Write-Host ("FAIL: " + $Message) -ForegroundColor Red
    $script:Failures++
}
function Check([string]$Name, [scriptblock]$Body) {
    $script:Checks++
    try {
        & $Body
    } catch {
        Fail ("{0}: {1}" -f $Name, $_.Exception.Message)
    }
}
function Ok([string]$Message) {
    Write-Host ("  ok: " + $Message) -ForegroundColor DarkGreen
}

if (-not $Work) { $Work = Join-Path $Root '.tmp\e2e-m2' }
$Cli = Join-Path $Root 'target\debug\ac-cli.exe'

if (-not $SkipBuild) {
    Push-Location $Root
    try {
        & cargo build -q -p ac-cli 2>&1 | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'cargo build -p ac-cli failed' }
    } finally { Pop-Location }
}
if (-not (Test-Path -LiteralPath $Cli)) { throw ("ac-cli not found: " + $Cli) }

if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Work | Out-Null

# ---------------------------------------------------------------------------
# fixture
# ---------------------------------------------------------------------------
$fixture = Join-Path $Work 'fixture'
$payload = Join-Path $fixture 'payload'
New-Item -ItemType Directory -Force -Path (Join-Path $payload 'nested\deep') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $payload 'empty') | Out-Null
[IO.File]::WriteAllText((Join-Path $payload 'hello.txt'), "hello archivekit`n")
[IO.File]::WriteAllText((Join-Path $payload 'nested\notes.md'), "# notes`nbody`n")
[IO.File]::WriteAllText((Join-Path $payload '中文 文件名.txt'), "unicode name`n")
$blob = New-Object byte[] (1024 * 1024)
[System.Random]::new(42).NextBytes($blob)
[IO.File]::WriteAllBytes((Join-Path $payload 'nested\deep\blob.bin'), $blob)

function Get-TreeFiles([string]$Root) {
    $map = @{}
    Get-ChildItem -LiteralPath $Root -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($Root.Length).TrimStart('\', '/')
        $map[$rel] = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
    }
    return $map
}
function Get-TreeDirs([string]$Root) {
    $set = New-Object 'System.Collections.Generic.HashSet[string]'
    Get-ChildItem -LiteralPath $Root -Recurse -Directory | ForEach-Object {
        $rel = $_.FullName.Substring($Root.Length).TrimStart('\', '/')
        [void]$set.Add($rel)
    }
    return $set
}

$expectedFiles = Get-TreeFiles $payload
$expectedDirs = Get-TreeDirs $payload

function Assert-SameTree([string]$Actual, [string]$Label) {
    $actualFiles = Get-TreeFiles $Actual
    if ($expectedFiles.Count -ne $actualFiles.Count) {
        throw ("{0}: file count {1} != {2}" -f $Label, $actualFiles.Count, $expectedFiles.Count)
    }
    foreach ($key in $expectedFiles.Keys) {
        if (-not $actualFiles.ContainsKey($key)) { throw ("{0}: missing file {1}" -f $Label, $key) }
        if ($actualFiles[$key] -ne $expectedFiles[$key]) { throw ("{0}: hash mismatch for {1}" -f $Label, $key) }
    }
    $actualDirs = Get-TreeDirs $Actual
    foreach ($dir in $expectedDirs) {
        if (-not $actualDirs.Contains($dir)) { throw ("{0}: missing directory {1}" -f $Label, $dir) }
    }
}

# ---------------------------------------------------------------------------
# round-trips
# ---------------------------------------------------------------------------
Write-Host '[e2e] create -> list -> extract, --into-folder never' -ForegroundColor Cyan
foreach ($case in @(
    @{ Fmt = 'zip'; Ext = 'zip' },
    @{ Fmt = 'tar'; Ext = 'tar' },
    @{ Fmt = 'tar.gz'; Ext = 'tar.gz' }
)) {
    $fmt = $case.Fmt
    $archive = Join-Path $Work ("roundtrip." + $case.Ext)
    $out = Join-Path $Work ("out-" + $case.Ext.Replace('.', '_'))
    Check "$fmt round-trip" {
        & $Cli create $archive $payload --format $fmt --level normal | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "create exited $LASTEXITCODE" }
        $listing = & $Cli list $archive
        if ($LASTEXITCODE -ne 0) { throw "list exited $LASTEXITCODE" }
        $joined = $listing -join "`n"
        foreach ($needle in @('payload/hello.txt', 'payload/nested/deep/blob.bin', 'payload/empty')) {
            if ($joined -notmatch [regex]::Escape($needle)) { throw "list misses $needle" }
        }
        & $Cli extract $archive $out --into-folder never --overwrite overwrite | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "extract exited $LASTEXITCODE" }
        Assert-SameTree (Join-Path $out 'payload') $fmt
        Ok ("${fmt}: " + $expectedFiles.Count + " files + " + $expectedDirs.Count + " dirs identical (SHA-256)")
    }
}

Write-Host '[e2e] tar.gz --into-folder auto keeps the single top-level folder' -ForegroundColor Cyan
$archive = Join-Path $Work 'roundtrip.tar.gz'
$auto = Join-Path $Work 'out-auto'
Check 'auto layout' {
    & $Cli extract $archive $auto --into-folder auto | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "extract exited $LASTEXITCODE" }
    $children = @(Get-ChildItem -LiteralPath $auto | Select-Object -ExpandProperty Name)
    if ($children.Count -ne 1 -or $children[0] -ne 'payload') {
        throw ("expected a single 'payload' child, found: " + ($children -join ', '))
    }
    Assert-SameTree (Join-Path $auto 'payload') 'auto'
    $temp = @(Get-ChildItem -LiteralPath $auto -Recurse -Force -Filter '.ac-tmp-*')
    if ($temp.Count -ne 0) { throw 'temp directory left behind' }
    Ok 'auto: payload unpacked without an extra nesting level'
}

Write-Host '[e2e] tar.gz --into-folder always wraps in the archive name' -ForegroundColor Cyan
$always = Join-Path $Work 'out-always'
Check 'always layout' {
    & $Cli extract $archive $always --into-folder always | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "extract exited $LASTEXITCODE" }
    Assert-SameTree (Join-Path $always 'roundtrip/payload') 'always'
    Ok 'always: extracted under roundtrip/payload'
}

Write-Host '[e2e] single-file gzip round-trip' -ForegroundColor Cyan
Check 'gz round-trip' {
    $gz = Join-Path $Work 'hello.txt.gz'
    & $Cli create $gz (Join-Path $payload 'hello.txt') --format gz | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "create exited $LASTEXITCODE" }
    $gzOut = Join-Path $Work 'out-gz'
    & $Cli extract $gz $gzOut --into-folder never | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "extract exited $LASTEXITCODE" }
    $expected = [IO.File]::ReadAllText((Join-Path $payload 'hello.txt'))
    $actual = [IO.File]::ReadAllText((Join-Path $gzOut 'hello.txt'))
    if ($expected -ne $actual) { throw 'decompressed text differs' }
    Ok 'gz: FNAME preserved and payload identical'
}

Write-Host '[e2e] bench' -ForegroundColor Cyan
Check 'bench' {
    $output = & $Cli bench --size-mib 8
    if ($LASTEXITCODE -ne 0) { throw "bench exited $LASTEXITCODE" }
    $joined = $output -join "`n"
    if ($joined -notmatch 'MiB/s') { throw 'bench printed no throughput' }
    foreach ($level in @('fast', 'normal', 'max')) {
        if ($joined -notmatch ("level=" + $level)) { throw "bench misses level=$level" }
    }
    Ok 'bench: three levels measured'
}

$leftovers = @(Get-ChildItem -LiteralPath $Work -Recurse -Force -Filter '*.part')
if ($leftovers.Count -ne 0) { Fail ("temp .part files left behind: " + $leftovers.Count) }

Write-Host ''
if ($script:Failures -eq 0) {
    Write-Host ("E2E M2: PASS (" + $script:Checks + " checks)") -ForegroundColor Green
    exit 0
} else {
    Write-Host ("E2E M2: FAIL (" + $script:Failures + " of " + $script:Checks + " checks)") -ForegroundColor Red
    exit 1
}