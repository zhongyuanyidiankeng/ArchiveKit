<#
.SYNOPSIS
    M4 acceptance check: a 500 MB+ single-entry RAR must extract with < 150 MB RSS growth.
.DESCRIPTION
    Generates a 512 MiB single-file payload, stores it in a real RAR with WinRAR 7.11
    (`Rar.exe a -m0`), then runs `ac-cli extract` while sampling the child process
    working set (RSS) with `Get-Process`-equivalent .NET calls every 20 ms.
    Also verifies the extracted payload size + SHA-256.
    The measured numbers are recorded in docs/HANDOFF.md.
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-rar-memory.ps1
#>
[CmdletBinding()]
param(
    [string]$Root = '',
    [string]$Work = '',
    [int]$SizeMiB = 512,
    [int]$MaxRssDeltaMB = 150,
    [switch]$SkipBuild,
    [switch]$Keep
)

$ErrorActionPreference = 'Stop'
if (-not $Root) { $Root = Split-Path -Parent $PSScriptRoot }
if (-not $Work) { $Work = Join-Path $Root '.tmp\verify-rar-memory' }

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
    $previous = $ErrorActionPreference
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
    } finally {
        $ErrorActionPreference = $previous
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
$rarCandidates = @()
if ($env:ProgramFiles) { $rarCandidates += (Join-Path $env:ProgramFiles 'WinRAR\Rar.exe') }
if (${env:ProgramFiles(x86)}) { $rarCandidates += (Join-Path ${env:ProgramFiles(x86)} 'WinRAR\Rar.exe') }
$rarCandidates += 'C:\Program Files\WinRAR\Rar.exe'
$Rar = Find-Tool -Name 'Rar.exe' -Candidates $rarCandidates
if (-not $Rar) {
    Write-Host 'FAIL: WinRAR Rar.exe not found (needed to build the large RAR fixture)' -ForegroundColor Red
    exit 1
}

if (-not $SkipBuild) {
    Write-Host 'building ac-cli ...' -NoNewline
    Push-Location $Root
    try {
        $result = Invoke-Native -Exe 'cargo' -Arguments @('build', '-p', 'ac-cli')
    } finally { Pop-Location }
    if ($result.Code -ne 0) {
        Write-Host ' FAIL'
        Write-Host $result.Text
        exit 1
    }
    Write-Host ' ok' -ForegroundColor DarkGreen
}
if (-not (Test-Path -LiteralPath $Cli)) {
    Write-Host ("FAIL: missing {0}" -f $Cli) -ForegroundColor Red
    exit 1
}
Write-Host ("ac-cli : {0}" -f $Cli)
Write-Host ("WinRAR : {0}" -f $Rar)

if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Path $Work -Force | Out-Null
$payload = Join-Path $Work 'payload.bin'
$archive = Join-Path $Work 'payload.rar'
$out = Join-Path $Work 'out'

# 1. Deterministic, incompressible-ish 1 MiB chunk repeated SizeMiB times.
Write-Host ("writing {0} MiB payload ..." -f $SizeMiB) -NoNewline
$chunk = New-Object byte[] (1MB)
for ($i = 0; $i -lt $chunk.Length; $i++) { $chunk[$i] = [byte](($i * 31 + 7) % 251) }
$fs = [System.IO.File]::Open($payload, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write)
try {
    for ($i = 0; $i -lt $SizeMiB; $i++) { $fs.Write($chunk, 0, $chunk.Length) }
} finally { $fs.Dispose() }
$size = (Get-Item -LiteralPath $payload).Length
Write-Host (" ok ({0} bytes)" -f $size) -ForegroundColor DarkGreen

# 2. Store it as one RAR entry with WinRAR 7.11 (-m0 = store).
Write-Host 'creating single-entry RAR (-m0) ...' -NoNewline
Push-Location $Work
try {
    $rarResult = Invoke-Native -Exe $Rar -Arguments @('a', '-m0', '-ep1', '-y', 'payload.rar', 'payload.bin')
} finally { Pop-Location }
if ($rarResult.Code -ne 0 -or -not (Test-Path -LiteralPath $archive)) {
    Write-Host ' FAIL'
    Fail ("Rar.exe exit {0}" -f $rarResult.Code)
    Write-Host $rarResult.Text
    exit 1
}
$archiveSize = (Get-Item -LiteralPath $archive).Length
Write-Host (" ok ({0} bytes)" -f $archiveSize) -ForegroundColor DarkGreen

# 3. Run ac-cli extract while sampling WorkingSet64 (= RSS) every 20 ms.
Write-Host 'extracting while sampling RSS ...' -NoNewline
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $Cli
$psi.Arguments = ('extract "{0}" "{1}" --into-folder never --overwrite overwrite' -f $archive, $out)
$psi.UseShellExecute = $false
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$psi.CreateNoWindow = $true
$proc = [System.Diagnostics.Process]::Start($psi)

$baseline = [long]0
$peak = [long]0
$samples = 0
$deadline = [DateTime]::UtcNow.AddMinutes(5)
while (-not $proc.HasExited) {
    if ([DateTime]::UtcNow -gt $deadline) {
        try { $proc.Kill() } catch { }
        Fail 'ac-cli extract timed out after 5 minutes'
        break
    }
    try {
        $proc.Refresh()
        $ws = $proc.WorkingSet64
        if ($samples -eq 0) { $baseline = $ws }
        if ($ws -gt $peak) { $peak = $ws }
        $samples++
    } catch { break }
    Start-Sleep -Milliseconds 20
}
$proc.WaitForExit()
$stdout = $proc.StandardOutput.ReadToEnd()
$stderr = $proc.StandardError.ReadToEnd()
$extractCode = $proc.ExitCode
Write-Host ' done' -ForegroundColor DarkGreen

if ($extractCode -ne 0) {
    Fail ("ac-cli exit {0}: {1} {2}" -f $extractCode, $stdout.Trim(), $stderr.Trim())
} else {
    Ok ("ac-cli: " + $stdout.Trim())
}

# 4. Payload integrity.
$outFile = Join-Path $out 'payload.bin'
if (-not (Test-Path -LiteralPath $outFile)) {
    Fail 'extracted payload.bin is missing'
} else {
    $outSize = (Get-Item -LiteralPath $outFile).Length
    if ($outSize -ne $size) { Fail ("size {0} != {1}" -f $outSize, $size) } else { Ok ("extracted size {0}" -f $outSize) }
    $srcHash = (Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash
    $dstHash = (Get-FileHash -LiteralPath $outFile -Algorithm SHA256).Hash
    if ($srcHash -ne $dstHash) { Fail ("sha256 mismatch {0} != {1}" -f $dstHash, $srcHash) } else { Ok ("sha256 {0}" -f $dstHash) }
}

# 5. RSS verdict (Get-Process WorkingSet64 sampling, baseline = first sample).
$baselineMB = [Math]::Round($baseline / 1MB, 1)
$peakMB = [Math]::Round($peak / 1MB, 1)
$deltaMB = [Math]::Round(($peak - $baseline) / 1MB, 1)
Write-Host ("RSS baseline: {0} MB, peak: {1} MB, delta: {2} MB (limit {3} MB, {4} samples)" -f $baselineMB, $peakMB, $deltaMB, $MaxRssDeltaMB, $samples)
if ($deltaMB -lt $MaxRssDeltaMB) {
    Ok ("RSS delta {0} MB < {1} MB" -f $deltaMB, $MaxRssDeltaMB)
} else {
    Fail ("RSS delta {0} MB >= {1} MB" -f $deltaMB, $MaxRssDeltaMB)
}

if (-not $Keep) {
    Remove-Item -LiteralPath $Work -Recurse -Force
}

if ($script:Failures -gt 0) {
    Write-Host ("VERIFY RAR MEMORY FAILED ({0} failure(s))" -f $script:Failures) -ForegroundColor Red
    exit 1
}
Write-Host 'VERIFY RAR MEMORY PASSED' -ForegroundColor Green
exit 0
