<#
.SYNOPSIS
    M6c 验收脚本：720×480 无横向滚动 / 10 万条目虚拟滚动 / 零硬编码颜色 / 键盘可达。
.DESCRIPTION
    1) 静态约定（虚拟滚动 36px、焦点环、Popover 样式、验收脚本与 harness 存在）
    2) check-colors.ps1 颜色门禁
    3) pnpm run build
    4) node scripts/verify-m6c-browser.mjs（Chrome CDP：设备模拟、截图像素校验、Tab/Esc/焦点环、100k 滚动帧率 + Tracing）
    5) 截图与 m6c-report.json 归档检查
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Continue'
$OutputEncoding = [System.Text.Encoding]::UTF8
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Desktop = Join-Path $RepoRoot 'apps/desktop'
$Src = Join-Path $Desktop 'src'
$UiDir = Join-Path $RepoRoot 'docs/ui'
$failures = New-Object System.Collections.Generic.List[string]

function Add-Failure { param([string]$Message) $script:failures.Add($Message) }

function Read-Text {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-Content -Raw -Encoding UTF8 -LiteralPath $Path)
}

function Assert-Match {
    param([string]$Path, [string]$Pattern, [string]$Label)
    $text = Read-Text $Path
    if ($null -eq $text) { Add-Failure ('缺少文件: ' + $Path); return }
    if ($text -notmatch $Pattern) { Add-Failure ($Label + ' 未匹配 /' + $Pattern + '/') }
}

function Resolve-Tool {
    param([string]$Name, [string]$Fallback)
    $cmd = Get-Command ($Name + '.cmd') -ErrorAction SilentlyContinue
    if (-not $cmd) { $cmd = Get-Command ($Name + '.exe') -ErrorAction SilentlyContinue }
    if (-not $cmd -and $Fallback -and (Test-Path $Fallback)) { $cmd = Get-Item $Fallback }
    if (-not $cmd) { return $null }
    return $cmd.Source
}

$NodeExe = Resolve-Tool -Name 'node' -Fallback $null
$PnpmExe = Resolve-Tool -Name 'pnpm' -Fallback (Join-Path $RepoRoot '.tools/pnpm.cmd')
$PowerShellExe = Resolve-Tool -Name 'powershell' -Fallback $null
if (-not $NodeExe) { Add-Failure '找不到 node，可执行浏览器验收脚本无法运行' }
if (-not $PnpmExe) { Add-Failure '找不到 pnpm，无法执行前端构建' }
if (-not $PowerShellExe) { Add-Failure '找不到 powershell，无法执行颜色门禁' }

# ---------- 1. 必需文件 ----------
$required = @(
    'scripts/verify-m6c-browser.mjs',
    'apps/desktop/tests/m6c-dialog-harness.html',
    'apps/desktop/tests/m6c-dialog-harness.ts'
)
foreach ($rel in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $RepoRoot $rel))) { Add-Failure ('缺少文件: ' + $rel) }
}

# ---------- 2. 静态约定 ----------
$archiveVue = Join-Path $Src 'views/Archive.vue'
Assert-Match $archiveVue '@tanstack/vue-virtual' 'Archive.vue 必须使用 @tanstack/vue-virtual'
Assert-Match $archiveVue 'useVirtualizer' 'Archive.vue 必须使用 useVirtualizer'
Assert-Match $archiveVue 'estimateSize:\s*\(\)\s*=>\s*36' 'Archive.vue 虚拟行高估算必须为 36px'
Assert-Match $archiveVue 'height:\s*36px' 'Archive.vue 行高 CSS 必须为 36px'
Assert-Match (Join-Path $Src 'styles/base.css') ':focus-visible' 'base.css 缺少全局 :focus-visible 焦点环'
Assert-Match (Join-Path $Src 'components/ui/Input.vue') 'focus-visible' 'Input.vue 必须为键盘焦点提供可见焦点环'
Assert-Match (Join-Path $Src 'components/ui/Popover.vue') ':global\(\.ak-popover\)' 'Popover.vue 的 .ak-popover 样式必须全局生效（Teleport 后 scoped 样式不命中）'

# ---------- 3. 颜色门禁 ----------
$colorGate = Join-Path $PSScriptRoot 'check-colors.ps1'
if (-not (Test-Path -LiteralPath $colorGate)) {
    Add-Failure '缺少 scripts/check-colors.ps1'
} elseif ($PowerShellExe) {
    Write-Host '[M6c] colors gate ...' -ForegroundColor Cyan
    $colorOut = & $PowerShellExe -NoProfile -ExecutionPolicy Bypass -File $colorGate 2>&1 | ForEach-Object { $_.ToString() }
    if ($LASTEXITCODE -ne 0) {
        Add-Failure ('颜色门禁失败: ' + ($colorOut -join ' | '))
    } else {
        Write-Host ('[colors] ' + ($colorOut -join ' ')) -ForegroundColor DarkGray
    }
}

# ---------- 4. pnpm build ----------
if ($PnpmExe) {
    Write-Host '[M6c] pnpm run build ...' -ForegroundColor Cyan
    Push-Location $Desktop
    $buildOut = & $PnpmExe run build 2>&1 | ForEach-Object { if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { $_.ToString() } }
    $buildCode = $LASTEXITCODE
    Pop-Location
    if ($buildCode -ne 0) {
        Add-Failure ('pnpm run build 失败 (exit ' + $buildCode + '): ' + (($buildOut | Select-Object -Last 6) -join ' | '))
    } else {
        Write-Host '[build] pnpm run build OK' -ForegroundColor DarkGray
    }
}

# ---------- 5. 浏览器验收（720×480 / 10 万条目 / 键盘） ----------
if ($NodeExe) {
    $browserScript = Join-Path $PSScriptRoot 'verify-m6c-browser.mjs'
    if (-not (Test-Path -LiteralPath $browserScript)) {
        Add-Failure '缺少 scripts/verify-m6c-browser.mjs'
    } else {
        Write-Host '[M6c] browser verification (Chrome CDP) ...' -ForegroundColor Cyan
        $browserLines = & $NodeExe $browserScript 2>&1 | ForEach-Object { if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { $_.ToString() } }
        $browserCode = $LASTEXITCODE
        foreach ($line in $browserLines) { Write-Host $line }
        if ($browserCode -ne 0) {
            Add-Failure ('verify-m6c-browser.mjs 失败 (exit ' + $browserCode + ')')
        }
    }
}

# ---------- 6. 归档产物检查 ----------
$shots = @(
    'm6c-720x480-home.png',
    'm6c-720x480-archive-100k.png',
    'm6c-720x480-archive-100k-search.png',
    'm6c-720x480-extract-popover.png',
    'm6c-720x480-compress-drawer.png',
    'm6c-720x480-tasks.png',
    'm6c-720x480-settings.png',
    'm6c-720x480-settings-custom.png',
    'm6c-720x480-dialog.png',
    'm6c-420x180-mini.png'
)
foreach ($shot in $shots) {
    $p = Join-Path $UiDir $shot
    if (-not (Test-Path -LiteralPath $p)) {
        Add-Failure ('缺少归档截图: docs/ui/' + $shot)
    } else {
        $len = (Get-Item -LiteralPath $p).Length
        if ($len -lt 3000) { Add-Failure ('归档截图过小: docs/ui/' + $shot + ' (' + $len + ' B)') }
    }
}
$report = Join-Path $UiDir 'm6c-report.json'
if (-not (Test-Path -LiteralPath $report)) { Add-Failure '缺少验收报告: docs/ui/m6c-report.json' }

# ---------- 汇总 ----------
Write-Host ''
if ($failures.Count -gt 0) {
    Write-Host ('M6c VERIFY FAILED: ' + $failures.Count + ' issue(s)') -ForegroundColor Red
    foreach ($f in $failures) { Write-Host ('  - ' + $f) -ForegroundColor Red }
    exit 1
}
Write-Host 'M6c VERIFY PASSED' -ForegroundColor Green
exit 0