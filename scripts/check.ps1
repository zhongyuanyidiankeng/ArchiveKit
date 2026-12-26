<#
.SYNOPSIS
    ArchiveKit 质量门禁：六关全绿才算一个里程碑完成。
.DESCRIPTION
    1) cargo fmt --all --check
    2) cargo clippy --workspace --all-targets -- -D warnings
    3) cargo test --workspace
    4) check-colors（前端零硬编码颜色门禁）
    5) pnpm typecheck
    6) pnpm build
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1 -SkipFrontend
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1 -E2E
#>
[CmdletBinding()]
param(
    [switch]$SkipFrontend,
    [switch]$E2E
)

# 注意：本机 ExecutionPolicy 默认 Restricted，请用 -ExecutionPolicy Bypass 调用本脚本。
$ErrorActionPreference = 'Continue'

$Root = Split-Path -Parent $PSScriptRoot
$Desktop = Join-Path $Root 'apps/desktop'

function Resolve-Tool {
    param([string]$Name, [string]$Fallback)
    $cmd = Get-Command ($Name + '.cmd') -ErrorAction SilentlyContinue
    if (-not $cmd) { $cmd = Get-Command ($Name + '.exe') -ErrorAction SilentlyContinue }
    if (-not $cmd -and $Fallback -and (Test-Path $Fallback)) { $cmd = Get-Item $Fallback }
    if (-not $cmd) {
        Write-Host ('ERROR: 找不到 {0}，请确认已安装且在当前 PATH 中。' -f $Name) -ForegroundColor Red
        exit 1
    }
    return $cmd.Source
}

$CargoExe = Resolve-Tool -Name 'cargo' -Fallback $null
$PnpmExe = Resolve-Tool -Name 'pnpm' -Fallback (Join-Path $Root '.tools/pnpm.cmd')
$PowerShellExe = Resolve-Tool -Name 'powershell' -Fallback $null

$Gates = [System.Collections.Generic.List[object]]::new()
$Gates.Add(@{ Label = 'fmt';    Dir = $Root;    Exe = $CargoExe; Args = @('fmt', '--all', '--check') })
$Gates.Add(@{ Label = 'clippy'; Dir = $Root;    Exe = $CargoExe; Args = @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings') })
$Gates.Add(@{ Label = 'test';   Dir = $Root;    Exe = $CargoExe; Args = @('test', '--workspace') })
if (-not $SkipFrontend) {
    $ColorGate = Join-Path $Root 'scripts/check-colors.ps1'
    $Gates.Add(@{ Label = 'colors';    Dir = $Root;    Exe = $PowerShellExe; Args = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $ColorGate) })
    $Gates.Add(@{ Label = 'typecheck'; Dir = $Desktop; Exe = $PnpmExe; Args = @('run', 'typecheck') })
    $Gates.Add(@{ Label = 'build';     Dir = $Desktop; Exe = $PnpmExe; Args = @('run', 'build') })
}
if ($E2E) {
    # 可选闸口：真实 ac-cli 端到端往返（create -> extract -> SHA-256 比对）。
    $E2EScript = Join-Path $Root 'scripts/e2e-m2.ps1'
    $Gates.Add(@{ Label = 'e2e'; Dir = $Root; Exe = $PowerShellExe; Args = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $E2EScript) })
}

# Tauri 在编译期会读取 frontendDist（apps/desktop/dist）；全新克隆时该目录不存在，
# 会让 clippy/test 直接编译失败。这里补一个占位产物，真正的 dist 由 pnpm build 覆盖。
$DistDir = Join-Path $Desktop 'dist'
if (-not (Test-Path $DistDir)) {
    New-Item -ItemType Directory -Force $DistDir | Out-Null
    Set-Content -LiteralPath (Join-Path $DistDir 'index.html') -Value '<!doctype html><title>ArchiveKit placeholder</title>' -Encoding UTF8
    Write-Host ('[prep] 已生成占位前端产物: ' + $DistDir) -ForegroundColor DarkGray
}
$Total = $Gates.Count
$Index = 0
$Clock = [System.Diagnostics.Stopwatch]::StartNew()

foreach ($Gate in $Gates) {
    $Index++
    if (-not (Test-Path $Gate.Dir)) {
        Write-Host ''
        Write-Host ('FAILED GATE: {0} (目录不存在: {1})' -f $Gate.Label, $Gate.Dir) -ForegroundColor Red
        exit 1
    }
    Write-Host ('[{0}/{1}] {2} ...' -f $Index, $Total, $Gate.Label) -ForegroundColor Cyan -NoNewline
    $Sw = [System.Diagnostics.Stopwatch]::StartNew()
    Push-Location $Gate.Dir
    $Output = @()
    try {
        $Output = & $Gate.Exe @($Gate.Args) 2>&1 | ForEach-Object { if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { $_.ToString() } }
        $Code = $LASTEXITCODE
    } catch {
        $Output += $_.ToString()
        $Code = 1
    } finally {
        Pop-Location
        $Sw.Stop()
    }
    if ($null -eq $Code) { $Code = 1 }
    if ($Code -ne 0) {
        Write-Host ''
        Write-Host ('FAILED GATE: {0} (exit {1})' -f $Gate.Label, $Code) -ForegroundColor Red
        Write-Host ('command: {0} {1} (cwd: {2})' -f $Gate.Exe, ($Gate.Args -join ' '), $Gate.Dir) -ForegroundColor Yellow
        Write-Host '--- raw output ---'
        Write-Host ($Output -join [Environment]::NewLine)
        Write-Host '--- end of output ---'
        exit 1
    }
    $Sec = $Sw.Elapsed.TotalSeconds.ToString('0.0', [System.Globalization.CultureInfo]::InvariantCulture)
    Write-Host (' OK ({0}s)' -f $Sec) -ForegroundColor Green
}

$Clock.Stop()
$TotalSec = $Clock.Elapsed.TotalSeconds.ToString('0.0', [System.Globalization.CultureInfo]::InvariantCulture)
Write-Host ('ALL {0} GATES PASSED ({1}s)' -f $Total, $TotalSec) -ForegroundColor Green
exit 0
