<#
.SYNOPSIS
    Third-party interop check for the 7Z backend (M3).
.DESCRIPTION
    The machine has no 7-Zip, so three independent implementations stand in for
    it (same precedent as M2c's WinRAR + bsdtar + Python):
      * Bandizip 7.38 console (bz.exe) - create / list / test / extract / password
      * WinRAR 7.11                     - extract (incl. encrypted headers)
      * bsdtar 3.8.9 (libarchive)       - list / extract (plain archives)
    Direction A: our create -> bz t + bz x + WinRAR + bsdtar.
    Direction B: bz c -> our list / extract.
    Also covers: wrong password -> WrongPassword, no password -> PasswordRequired,
    encrypted names, levels fast/normal/max, solid / --no-solid, corrupt files.
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-sevenz.ps1
#>
[CmdletBinding()]
param(
    [string]$Root = '',
    [string]$Work = '',
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Split-Path -Parent $PSScriptRoot }
if (-not $Work) { $Work = Join-Path $Root '.tmp\verify-7z' }
$script:Failures = 0

function Fail([string]$Message) {
    Write-Host ("  FAIL: " + $Message) -ForegroundColor Red
    $script:Failures++
}
function Ok([string]$Message) {
    Write-Host ("  ok: " + $Message) -ForegroundColor DarkGreen
}

function Invoke-Native {
    param([string]$Exe, [string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    $lines = @()
    $code = 1
    try {
        $lines = & $Exe @Arguments 2>&1 | ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { $_.ToString() }
        }
        $code = $LASTEXITCODE
    } catch {
        $lines = @($_.Exception.Message)
        $code = 1
    }
    if ($null -eq $code) { $code = 1 }
    return [pscustomobject]@{ Code = [int]$code; Text = (($lines | ForEach-Object { "$_" }) -join "`n") }
}

function Find-Tool {
    param([string[]]$Candidates, [string]$Name)
    foreach ($candidate in $Candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { return $candidate }
    }
    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

$Cli = Join-Path $Root 'target\debug\ac-cli.exe'
$bzCandidates = @('D:\software\Bandizip\bz.exe')
if ($env:ProgramFiles) { $bzCandidates += (Join-Path $env:ProgramFiles 'Bandizip\bz.exe') }
if (${env:ProgramFiles(x86)}) { $bzCandidates += (Join-Path ${env:ProgramFiles(x86)} 'Bandizip\bz.exe') }
$Bz = Find-Tool -Name 'bz.exe' -Candidates $bzCandidates

$rarCandidates = @()
if ($env:ProgramFiles) { $rarCandidates += (Join-Path $env:ProgramFiles 'WinRAR\WinRAR.exe') }
if (${env:ProgramFiles(x86)}) { $rarCandidates += (Join-Path ${env:ProgramFiles(x86)} 'WinRAR\WinRAR.exe') }
$WinRar = Find-Tool -Name 'WinRAR.exe' -Candidates $rarCandidates

$Bsdtar = Find-Tool -Name 'tar.exe' -Candidates @((Join-Path $env:SystemRoot 'System32\tar.exe'))

if (-not $Bz) {
    Write-Host 'BLOCKED: Bandizip bz.exe not found - cannot run the 7Z interop check.' -ForegroundColor Red
    exit 2
}

if (-not $SkipBuild) {
    Push-Location $Root
    try {
        $build = Invoke-Native -Exe 'cargo' -Arguments @('build', '-q', '-p', 'ac-cli')
        if ($build.Code -ne 0) { throw ("cargo build failed:`n" + $build.Text) }
    } finally { Pop-Location }
}
if (-not (Test-Path -LiteralPath $Cli)) { throw ("ac-cli not found: " + $Cli) }

if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Work | Out-Null

# ---------------------------------------------------------------- fixture ---
$fixture = Join-Path $Work 'fixture'
$payload = Join-Path $fixture 'payload'
New-Item -ItemType Directory -Force -Path (Join-Path $payload 'nested') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $payload 'empty') | Out-Null
[IO.File]::WriteAllText((Join-Path $payload 'hello.txt'), "hello 7z interop`n")
[IO.File]::WriteAllText((Join-Path $payload 'nested\中文.txt'), "unicode payload`n")
[IO.File]::WriteAllBytes((Join-Path $payload 'zero.bin'), [byte[]]@())
$blob = New-Object byte[] (512 * 1024)
[System.Random]::new(7).NextBytes($blob)
[IO.File]::WriteAllBytes((Join-Path $payload 'nested\blob.bin'), $blob)

function Get-TreeFiles([string]$Dir) {
    $map = @{}
    if (-not (Test-Path -LiteralPath $Dir)) { return $map }
    Get-ChildItem -LiteralPath $Dir -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($Dir.Length).TrimStart('\', '/')
        $map[$rel] = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
    }
    return $map
}

function Compare-Tree([string]$ExpectedRoot, [string]$ActualRoot, [string]$Label) {
    $expected = Get-TreeFiles $ExpectedRoot
    $actual = Get-TreeFiles $ActualRoot
    $bad = @()
    foreach ($key in $expected.Keys) {
        if (-not $actual.ContainsKey($key)) { $bad += ("missing " + $key) }
        elseif ($actual[$key] -ne $expected[$key]) { $bad += ("differs " + $key) }
    }
    if ($actual.Count -ne $expected.Count) { $bad += ("count " + $actual.Count + " != " + $expected.Count) }
    if ($bad.Count -gt 0) { Fail ($Label + ": " + ($bad -join '; ')) }
    else { Ok ($Label + ": tree identical (" + $expected.Count + " files)") }
}

function Run-Cli([string[]]$Arguments) {
    return Invoke-Native -Exe $Cli -Arguments $Arguments
}

function Expect-Cli-Error([string[]]$Arguments, [string]$Code, [string]$Label) {
    $result = Run-Cli $Arguments
    if ($result.Code -ne 2) { Fail ($Label + ": exit " + $result.Code + " (expected 2)`n" + $result.Text); return }
    if ($result.Text -notmatch ("error\[" + [regex]::Escape($Code) + "\]")) {
        Fail ($Label + ": expected error[" + $Code + "], got:`n" + $result.Text)
        return
    }
    Ok ($Label + ": error[" + $Code + "] exit 2")
}

function Extract-With-Bz([string]$Archive, [string]$Dest, [string[]]$Extra) {
    New-Item -ItemType Directory -Force -Path $Dest | Out-Null
    $argv = @('x', '-y', ('-o:' + $Dest)) + $Extra + @($Archive)
    return Invoke-Native -Exe $Bz -Arguments $argv
}

function Extract-With-WinRar([string]$Archive, [string]$Dest, [string[]]$Extra) {
    New-Item -ItemType Directory -Force -Path $Dest | Out-Null
    $argList = @('x', '-y', '-o+') + $Extra + @($Archive, ($Dest + '\'))
    $proc = Start-Process -FilePath $WinRar -ArgumentList $argList -Wait -PassThru -WindowStyle Hidden
    return $proc.ExitCode
}

# ============================================================ direction A ===
Write-Host '[verify] our create -> Bandizip test / list / extract' -ForegroundColor Cyan
$solid = Join-Path $Work 'ours-solid.7z'
$r = Run-Cli @('create', $solid, $payload)
if ($r.Code -ne 0) { Fail ("create solid: " + $r.Text) } else { Ok 'create solid.7z' }

$t = Invoke-Native -Exe $Bz -Arguments @('t', $solid)
if ($t.Code -ne 0) { Fail ("bz.exe t solid: exit " + $t.Code + "`n" + $t.Text) } else { Ok 'bz.exe t: ours-solid.7z OK' }

$l = Invoke-Native -Exe $Bz -Arguments @('l', $solid)
if ($l.Code -ne 0 -or $l.Text -notmatch 'payload\\hello\.txt') { Fail ("bz.exe l solid:`n" + $l.Text) } else { Ok 'bz.exe l: lists payload\hello.txt' }

$x = Extract-With-Bz -Archive $solid -Dest (Join-Path $Work 'bz-x-solid') -Extra @()
if ($x.Code -ne 0) { Fail ("bz.exe x solid: " + $x.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'bz-x-solid\payload') -Label 'Bandizip extract of ours-solid.7z' }
if (Test-Path -LiteralPath (Join-Path $Work 'bz-x-solid\payload\empty')) { Ok 'Bandizip restored the empty directory' } else { Fail 'Bandizip extract lost the empty directory' }

if ($WinRar) {
    $code = Extract-With-WinRar -Archive $solid -Dest (Join-Path $Work 'rar-solid') -Extra @()
    if ($code -ne 0) { Fail ("WinRAR exit " + $code) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'rar-solid\payload') -Label 'WinRAR extract of ours-solid.7z' }
} else { Write-Host '  (WinRAR not installed, skipped)' -ForegroundColor Yellow }

if ($Bsdtar) {
    $bs = Invoke-Native -Exe $Bsdtar -Arguments @('-tf', $solid)
    if ($bs.Code -ne 0 -or $bs.Text -notmatch 'payload/hello\.txt') { Fail ("bsdtar list:`n" + $bs.Text) } else { Ok 'bsdtar -tf: lists payload/hello.txt' }
    $bsDest = Join-Path $Work 'bsdtar-solid'
    New-Item -ItemType Directory -Force -Path $bsDest | Out-Null
    $bsx = Invoke-Native -Exe $Bsdtar -Arguments @('-xf', $solid, '-C', $bsDest)
    if ($bsx.Code -ne 0) { Fail ("bsdtar extract: " + $bsx.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $bsDest 'payload') -Label 'bsdtar extract of ours-solid.7z' }
} else { Write-Host '  (bsdtar not installed, skipped)' -ForegroundColor Yellow }

Write-Host '[verify] --no-solid' -ForegroundColor Cyan
$perEntry = Join-Path $Work 'ours-per-entry.7z'
$r = Run-Cli @('create', $perEntry, $payload, '--no-solid')
if ($r.Code -ne 0) { Fail ("create --no-solid: " + $r.Text) } else { Ok 'create --no-solid 7z' }
$t = Invoke-Native -Exe $Bz -Arguments @('t', $perEntry)
if ($t.Code -ne 0) { Fail ("bz.exe t --no-solid: " + $t.Text) } else { Ok 'bz.exe t: ours-per-entry.7z OK' }
$x = Extract-With-Bz -Archive $perEntry -Dest (Join-Path $Work 'bz-x-per') -Extra @()
if ($x.Code -ne 0) { Fail ("bz.exe x --no-solid: " + $x.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'bz-x-per\payload') -Label 'Bandizip extract of ours-per-entry.7z' }

# ============================================================== passwords ===
Write-Host '[verify] passwords (our create -> Bandizip, our extract)' -ForegroundColor Cyan
$enc = Join-Path $Work 'ours-enc.7z'
$r = Run-Cli @('create', $enc, $payload, '--password', 's3cret')
if ($r.Code -ne 0) { Fail ("create --password: " + $r.Text) } else { Ok 'create encrypted 7z' }

$t = Invoke-Native -Exe $Bz -Arguments @('t', '-p:s3cret', $enc)
if ($t.Code -ne 0) { Fail ("bz.exe t -p (right pw): " + $t.Text) } else { Ok 'bz.exe t -p:s3cret: OK' }
$t = Invoke-Native -Exe $Bz -Arguments @('t', $enc)
if ($t.Code -eq 0) { Fail 'bz.exe t without password must fail' } else { Ok ("bz.exe t (no password): exit " + $t.Code + " as expected") }
$t = Invoke-Native -Exe $Bz -Arguments @('t', '-p:wrong', $enc)
if ($t.Code -eq 0) { Fail 'bz.exe t with a wrong password must fail' } else { Ok ("bz.exe t (wrong password): exit " + $t.Code + " as expected") }

$x = Extract-With-Bz -Archive $enc -Dest (Join-Path $Work 'bz-x-enc') -Extra @('-p:s3cret')
if ($x.Code -ne 0) { Fail ("bz.exe x -p: " + $x.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'bz-x-enc\payload') -Label 'Bandizip extract of ours-enc.7z' }

Expect-Cli-Error -Arguments @('extract', $enc, (Join-Path $Work 'cli-enc-nopw')) -Code 'PasswordRequired' -Label 'ac-cli extract without password'
Expect-Cli-Error -Arguments @('extract', $enc, (Join-Path $Work 'cli-enc-bad'), '--password', 'wrong') -Code 'WrongPassword' -Label 'ac-cli extract wrong password'
$r = Run-Cli @('extract', $enc, (Join-Path $Work 'cli-enc-ok'), '--password', 's3cret')
if ($r.Code -ne 0) { Fail ("ac-cli extract right password: " + $r.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'cli-enc-ok\payload') -Label 'ac-cli extract of ours-enc.7z' }

Write-Host '[verify] encrypted names (--encrypt-names)' -ForegroundColor Cyan
$names = Join-Path $Work 'ours-names.7z'
$r = Run-Cli @('create', $names, $payload, '--password', 's3cret', '--encrypt-names')
if ($r.Code -ne 0) { Fail ("create --encrypt-names: " + $r.Text) } else { Ok 'create 7z with encrypted names' }

$l = Invoke-Native -Exe $Bz -Arguments @('l', $names)
if ($l.Code -eq 0) { Fail 'bz.exe l must fail without the password (header encrypted)' } else { Ok ("bz.exe l (no password): exit " + $l.Code + " as expected") }
$l = Invoke-Native -Exe $Bz -Arguments @('l', '-p:s3cret', $names)
if ($l.Code -ne 0 -or $l.Text -notmatch 'payload\\hello\.txt') { Fail ("bz.exe l -p (encrypted names):`n" + $l.Text) } else { Ok 'bz.exe l -p:s3cret: lists payload\hello.txt' }
$t = Invoke-Native -Exe $Bz -Arguments @('t', '-p:s3cret', $names)
if ($t.Code -ne 0) { Fail ("bz.exe t -p (encrypted names): " + $t.Text) } else { Ok 'bz.exe t -p:s3cret: OK' }

Expect-Cli-Error -Arguments @('list', $names) -Code 'PasswordRequired' -Label 'ac-cli list without password (encrypted names)'
$r = Run-Cli @('list', $names, '--password', 's3cret')
if ($r.Code -ne 0 -or $r.Text -notmatch 'payload/hello\.txt') { Fail ("ac-cli list --password:`n" + $r.Text) } else { Ok 'ac-cli list --password: sees payload/hello.txt' }
Expect-Cli-Error -Arguments @('extract', $names, (Join-Path $Work 'cli-names-bad'), '--password', 'nope') -Code 'WrongPassword' -Label 'ac-cli extract wrong header password'
$r = Run-Cli @('extract', $names, (Join-Path $Work 'cli-names-ok'), '--password', 's3cret')
if ($r.Code -ne 0) { Fail ("ac-cli extract encrypted names: " + $r.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'cli-names-ok\payload') -Label 'ac-cli extract of ours-names.7z' }

if ($WinRar) {
    $code = Extract-With-WinRar -Archive $names -Dest (Join-Path $Work 'rar-names') -Extra @('-ps3cret')
    if ($code -ne 0) { Fail ("WinRAR encrypted names exit " + $code) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'rar-names\payload') -Label 'WinRAR extract of ours-names.7z' }
}

# ============================================================ direction B ===
Write-Host '[verify] Bandizip create -> our list / extract' -ForegroundColor Cyan
$bzPlain = Join-Path $Work 'bz-plain.7z'
Push-Location $fixture
try {
    $c = Invoke-Native -Exe $Bz -Arguments @('c', '-fmt:7z', '-y', $bzPlain, 'payload')
} finally { Pop-Location }
if ($c.Code -ne 0) { Fail ("bz.exe c: " + $c.Text) } else { Ok 'bz.exe c -fmt:7z: bz-plain.7z' }

$r = Run-Cli @('list', $bzPlain)
if ($r.Code -ne 0 -or $r.Text -notmatch 'payload/hello\.txt') { Fail ("ac-cli list of Bandizip archive:`n" + $r.Text) } else { Ok 'ac-cli list: sees payload/hello.txt' }
$r = Run-Cli @('extract', $bzPlain, (Join-Path $Work 'cli-bz-plain'))
if ($r.Code -ne 0) { Fail ("ac-cli extract of Bandizip archive: " + $r.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'cli-bz-plain\payload') -Label 'ac-cli extract of bz-plain.7z' }

Write-Host '[verify] Bandizip encrypted create -> our list / extract' -ForegroundColor Cyan
$bzEnc = Join-Path $Work 'bz-enc.7z'
Push-Location $fixture
try {
    $c = Invoke-Native -Exe $Bz -Arguments @('c', '-fmt:7z', '-p:s3cret', '-y', $bzEnc, 'payload')
} finally { Pop-Location }
if ($c.Code -ne 0) { Fail ("bz.exe c -p: " + $c.Text) } else { Ok 'bz.exe c -p:s3cret: bz-enc.7z (Bandizip encrypts the header too)' }

# Bandizip -p on 7z encrypts the file names as well, so listing needs the password.
Expect-Cli-Error -Arguments @('list', $bzEnc) -Code 'PasswordRequired' -Label 'ac-cli list of Bandizip encrypted archive (no password)'
Expect-Cli-Error -Arguments @('extract', $bzEnc, (Join-Path $Work 'cli-bz-enc-bad'), '--password', 'wrong') -Code 'WrongPassword' -Label 'ac-cli extract of Bandizip encrypted archive (wrong password)'
$r = Run-Cli @('extract', $bzEnc, (Join-Path $Work 'cli-bz-enc-ok'), '--password', 's3cret')
if ($r.Code -ne 0) { Fail ("ac-cli extract of Bandizip encrypted archive: " + $r.Text) } else { Compare-Tree -ExpectedRoot $payload -ActualRoot (Join-Path $Work 'cli-bz-enc-ok\payload') -Label 'ac-cli extract of bz-enc.7z' }

# ================================================================= levels ===
Write-Host '[verify] levels fast / normal / max' -ForegroundColor Cyan
# The binary fixture above is incompressible; use structured text so presets
# 1 / 5 / 9 actually differ.
$levelPayload = Join-Path $Work 'level-payload'
New-Item -ItemType Directory -Force -Path $levelPayload | Out-Null
$words = @('archive', 'seven', 'lzma', 'solid', 'header', 'entry', 'stream', 'buffer', 'windows', 'unicode', 'checksum', 'payload')
$sb = New-Object System.Text.StringBuilder
$rng = [System.Random]::new(11)
while ($sb.Length -lt 1048576) {
    $count = 3 + $rng.Next(0, 9)
    for ($i = 0; $i -lt $count; $i++) {
        if ($i -gt 0) { [void]$sb.Append(' ') }
        [void]$sb.Append($words[$rng.Next(0, $words.Count)])
    }
    [void]$sb.AppendLine()
}
[IO.File]::WriteAllText((Join-Path $levelPayload 'big.txt'), $sb.ToString())

$sizes = @()
foreach ($level in @('fast', 'normal', 'max')) {
    $archive = Join-Path $Work ("level-" + $level + ".7z")
    $r = Run-Cli @('create', $archive, $levelPayload, '--level', $level)
    if ($r.Code -ne 0) { Fail ("create --level " + $level + ": " + $r.Text); continue }
    $size = (Get-Item -LiteralPath $archive).Length
    $sizes += $size
    $t = Invoke-Native -Exe $Bz -Arguments @('t', $archive)
    if ($t.Code -ne 0) { Fail ("bz.exe t level " + $level + ": " + $t.Text) } else { Ok ("level " + $level + ": " + $size + " bytes, bz.exe t OK") }
}
if ($sizes.Count -eq 3) {
    if ($sizes[0] -gt $sizes[1] -and $sizes[1] -gt $sizes[2]) { Ok ("LZMA2 presets shrink monotonically: " + ($sizes -join ' > ')) }
    else { Fail ("level sizes are not decreasing: " + ($sizes -join ', ')) }
}

# ================================================================ corrupt ===
Write-Host '[verify] corrupt archives -> Corrupt, never a panic' -ForegroundColor Cyan
$bytes = [IO.File]::ReadAllBytes($solid)

$truncated = Join-Path $Work 'truncated.7z'
[IO.File]::WriteAllBytes($truncated, $bytes[0..19])
Expect-Cli-Error -Arguments @('list', $truncated) -Code 'Corrupt' -Label 'truncated 7z'

$badHeader = Join-Path $Work 'bad-header.7z'
$copy = [byte[]]$bytes.Clone()
$copy[$copy.Length - 1] = $copy[$copy.Length - 1] -bxor 0xFF
[IO.File]::WriteAllBytes($badHeader, $copy)
Expect-Cli-Error -Arguments @('list', $badHeader) -Code 'Corrupt' -Label 'flipped header byte'

$badData = Join-Path $Work 'bad-data.7z'
$copy = [byte[]]$bytes.Clone()
$copy[40] = $copy[40] -bxor 0xFF
[IO.File]::WriteAllBytes($badData, $copy)
Expect-Cli-Error -Arguments @('extract', $badData, (Join-Path $Work 'cli-bad-data')) -Code 'Corrupt' -Label 'flipped data byte'

Write-Host ''
if ($script:Failures -eq 0) {
    Write-Host '7Z VERIFY: PASS' -ForegroundColor Green
    exit 0
}
Write-Host ("7Z VERIFY: FAIL (" + $script:Failures + ")") -ForegroundColor Red
exit 1