<#
.SYNOPSIS
    M6a 验收脚本：tokens / base.css / 15 个 UI 组件 / 主题机制 / 颜色门禁。
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Continue'
$RepoRoot = Split-Path -Parent $PSScriptRoot
$Src = Join-Path $RepoRoot 'apps/desktop/src'
$UiDir = Join-Path $Src 'components/ui'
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
    if ($text -notmatch $Pattern) { Add-Failure ($Label + ' :: ' + (Split-Path -Leaf $Path) + ' 未匹配 /' + $Pattern + '/') }
}

# ---------- 1. tokens.css（§8.1 原样） ----------
$tokensPath = Join-Path $Src 'styles/tokens.css'
$tokens = Read-Text $tokensPath
if ($null -eq $tokens) {
    Add-Failure '缺少 styles/tokens.css'
} else {
    $lightVars = @('--bg','--surface','--surface-2','--border','--text','--text-2','--text-3','--accent','--accent-soft','--on-accent','--success','--warning','--danger','--radius-lg','--radius','--radius-sm','--shadow','--font','--ease')
    foreach ($v in $lightVars) {
        if ($tokens -notmatch ('(?<![A-Za-z0-9_-])' + [regex]::Escape($v) + '\s*:')) { Add-Failure ('tokens.css 缺少变量 ' + $v) }
    }
    if ($tokens -notmatch ':root\[data-theme=''dark''\]') { Add-Failure "tokens.css 缺少 :root[data-theme='dark'] 主题" }
    if ($tokens -notmatch '#F7F8FA' -or $tokens -notmatch '#0F1115') { Add-Failure 'tokens.css 未保持 §8.1 原始取值（#F7F8FA / #0F1115）' }
    $darkIdx = $tokens.IndexOf(":root[data-theme='dark']")
    if ($darkIdx -ge 0) {
        $darkBlock = $tokens.Substring($darkIdx)
        $darkVars = @('--bg','--surface','--surface-2','--border','--text','--text-2','--text-3','--accent','--accent-soft','--on-accent','--shadow')
        foreach ($v in $darkVars) {
            if ($darkBlock -notmatch ('(?<![A-Za-z0-9_-])' + [regex]::Escape($v) + '\s*:')) { Add-Failure ('tokens.css dark 块缺少变量 ' + $v) }
        }
    }
}

# ---------- 2. base.css（reset / tabular-nums / 动效约束） ----------
$basePath = Join-Path $Src 'styles/base.css'
$base = Read-Text $basePath
if ($null -eq $base) {
    Add-Failure '缺少 styles/base.css'
} else {
    Assert-Match $basePath "tokens\.css" 'base.css 必须引入 tokens.css'
    Assert-Match $basePath 'box-sizing\s*:\s*border-box' 'base.css 缺少 reset (box-sizing)'
    Assert-Match $basePath 'font-variant-numeric\s*:\s*tabular-nums' 'base.css 缺少 tabular-nums'
    Assert-Match $basePath 'color-scheme\s*:\s*light' 'base.css 缺少 data-theme light color-scheme'
    Assert-Match $basePath 'color-scheme\s*:\s*dark' 'base.css 缺少 data-theme dark color-scheme'
}

# 动效时长 150-200ms（不含 tokens.css）
$styleFiles = @(Get-ChildItem -LiteralPath $Src -Recurse -File | Where-Object {
    ($_.Extension -ieq '.vue' -or $_.Extension -ieq '.css') -and ($_.Name -ine 'tokens.css')
})
foreach ($f in $styleFiles) {
    $text = Get-Content -Raw -Encoding UTF8 -LiteralPath $f.FullName
    foreach ($m in [regex]::Matches($text, '(?<![\d.])(\d+(?:\.\d+)?)ms\b')) {
        $ms = [double]::Parse($m.Groups[1].Value, [System.Globalization.CultureInfo]::InvariantCulture)
        if ($ms -lt 150 -or $ms -gt 200) {
            Add-Failure ('动效时长越界 (' + $ms + 'ms): ' + $f.FullName)
        }
    }
}

# ---------- 3. components/ui（15 个） ----------
$components = @('Button','IconButton','Input','Dialog','Drawer','Progress','Toast','SegmentedControl','Chip','Switch','Badge','ScrollArea','EmptyState','Tooltip','ContextMenu')
$rekaComponents = @('Dialog','Drawer','Progress','Toast','SegmentedControl','Switch','ScrollArea','Tooltip','ContextMenu')
$indexText = Read-Text (Join-Path $UiDir 'index.ts')
foreach ($c in $components) {
    $p = Join-Path $UiDir ($c + '.vue')
    $text = Read-Text $p
    if ($null -eq $text) { Add-Failure ('缺少组件 ' + $c + '.vue'); continue }
    if ($text -notmatch '<template>') { Add-Failure ($c + '.vue 缺少 <template>') }
    if ($text -notmatch '<script setup lang="ts">') { Add-Failure ($c + '.vue 缺少 <script setup lang="ts">') }
    if ($null -ne $indexText -and $indexText -notmatch ('\b' + $c + '\b')) { Add-Failure ('index.ts 未导出 ' + $c) }
    if ($rekaComponents -contains $c -and $text -notmatch "from 'reka-ui'") { Add-Failure ($c + '.vue 未使用 reka-ui') }
    if ($c -eq 'Button' -or $c -eq 'EmptyState') {
        if ($text -notmatch 'lucide-vue-next') { Add-Failure ($c + '.vue 未使用 lucide-vue-next 图标') }
    }
}
$toastHelper = Read-Text (Join-Path $UiDir 'toast.ts')
if ($null -eq $toastHelper) { Add-Failure '缺少 components/ui/toast.ts（toastManager / toast 服务）' }
elseif ($toastHelper -notmatch 'createToastManager') { Add-Failure 'toast.ts 未使用 reka-ui createToastManager' }

# ---------- 4. 主题 ----------
$themePath = Join-Path $Src 'theme.ts'
$themeText = Read-Text $themePath
if ($null -eq $themeText) {
    Add-Failure '缺少 src/theme.ts'
} else {
    foreach ($needle in @('resolveTheme','applyTheme','isThemePreference','readStoredTheme','writeStoredTheme','data-theme')) {
        if ($themeText -notmatch [regex]::Escape($needle)) { Add-Failure ('theme.ts 缺少 ' + $needle) }
    }
}
$useThemePath = Join-Path $Src 'composables/useTheme.ts'
$useThemeText = Read-Text $useThemePath
if ($null -eq $useThemeText) {
    Add-Failure '缺少 src/composables/useTheme.ts'
} else {
    if ($useThemeText -notmatch 'prefers-color-scheme') { Add-Failure 'useTheme.ts 未监听 prefers-color-scheme' }
    if ($useThemeText -notmatch 'matchMedia') { Add-Failure 'useTheme.ts 未使用 matchMedia' }
    if ($useThemeText -notmatch 'applyTheme') { Add-Failure 'useTheme.ts 未调用 applyTheme' }
    if ($useThemeText -notmatch 'addEventListener' -or $useThemeText -notmatch 'removeEventListener') { Add-Failure 'useTheme.ts 缺少系统主题监听/清理' }
}
$settingsPath = Join-Path $Src 'stores/settings.ts'
$settingsText = Read-Text $settingsPath
if ($null -eq $settingsText) {
    Add-Failure '缺少 stores/settings.ts'
} else {
    foreach ($needle in @('setTheme','restoreTheme','theme')) {
        if ($settingsText -notmatch [regex]::Escape($needle)) { Add-Failure ('settings store 缺少 ' + $needle) }
    }
}
$appText = Read-Text (Join-Path $Src 'App.vue')
if ($null -eq $appText -or $appText -notmatch 'useTheme') { Add-Failure 'App.vue 未接入 useTheme()' }
$mainText = Read-Text (Join-Path $Src 'main.ts')
if ($null -eq $mainText -or $mainText -notmatch 'restoreTheme') { Add-Failure 'main.ts 未在挂载前 restoreTheme()' }

# 主题纯逻辑单测（Node）
$nodeExe = (Get-Command 'node.exe' -ErrorAction SilentlyContinue)
if (-not $nodeExe) { Add-Failure '找不到 node，无法运行主题单测' }
else {
    $themeTest = Join-Path $PSScriptRoot 'verify-m6a-theme.mjs'
    $out = & $nodeExe.Source $themeTest 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { Add-Failure ('主题单测失败: ' + $out.Trim()) }
    else { Write-Host ('[theme] ' + $out.Trim()) -ForegroundColor DarkGray }
}

# ---------- 5. 颜色门禁 ----------
$checkPs1 = Read-Text (Join-Path $PSScriptRoot 'check.ps1')
if ($null -eq $checkPs1 -or $checkPs1 -notmatch 'check-colors\.ps1') { Add-Failure 'scripts/check.ps1 未接入 check-colors.ps1' }

$checkColors = Join-Path $PSScriptRoot 'check-colors.ps1'
if (-not (Test-Path -LiteralPath $checkColors)) {
    Add-Failure '缺少 scripts/check-colors.ps1'
} else {
    $realOut = & powershell -NoProfile -ExecutionPolicy Bypass -File $checkColors 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { Add-Failure ('颜色门禁对真实源码失败: ' + $realOut.Trim()) }
    else { Write-Host ('[colors] ' + $realOut.Trim()) -ForegroundColor DarkGray }

    $tmpRoot = Join-Path $RepoRoot '.tmp'
    $fixtureDir = Join-Path $tmpRoot 'color-gate-fixture'
    $cleanDir = Join-Path $tmpRoot 'color-gate-clean'
    $guard = [System.IO.Path]::GetFullPath($tmpRoot)
    foreach ($dir in @($fixtureDir, $cleanDir)) {
        $full = [System.IO.Path]::GetFullPath($dir)
        if (-not $full.StartsWith($guard, [System.StringComparison]::OrdinalIgnoreCase)) { throw ('临时目录越界: ' + $full) }
        if (Test-Path -LiteralPath $full) { Remove-Item -LiteralPath $full -Recurse -Force }
        New-Item -ItemType Directory -Force -Path $full | Out-Null
    }
    try {
        Set-Content -LiteralPath (Join-Path $fixtureDir 'BadHex.vue') -Value '<template><div /></template><style scoped>.x { color: #abc; }</style>' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $fixtureDir 'bad.css') -Value '.a { color: rgb(1, 2, 3); } .b { color: hsl(1, 2%, 3%); } .c { background: linear-gradient(red, blue); }' -Encoding UTF8
        Set-Content -LiteralPath (Join-Path $cleanDir 'Ok.vue') -Value '<template><div class="ok" /></template><style scoped>.ok { color: var(--text); }</style>' -Encoding UTF8

        $badOut = & powershell -NoProfile -ExecutionPolicy Bypass -File $checkColors -SourceRoot $fixtureDir 2>&1 | Out-String
        if ($LASTEXITCODE -eq 0) { Add-Failure '颜色门禁负样例未被拦截（应失败）' }
        if ($badOut -notmatch 'BadHex\.vue' -or $badOut -notmatch 'bad\.css') { Add-Failure '颜色门禁负样例输出缺少文件名' }

        $cleanOut = & powershell -NoProfile -ExecutionPolicy Bypass -File $checkColors -SourceRoot $cleanDir 2>&1 | Out-String
        if ($LASTEXITCODE -ne 0) { Add-Failure ('颜色门禁正样例误报: ' + $cleanOut.Trim()) }
    } finally {
        foreach ($dir in @($fixtureDir, $cleanDir)) {
            $full = [System.IO.Path]::GetFullPath($dir)
            if ($full.StartsWith($guard, [System.StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $full)) {
                Remove-Item -LiteralPath $full -Recurse -Force
            }
        }
    }
}

if ($failures.Count -gt 0) {
    Write-Host ('M6a VERIFY FAILED: {0} issue(s)' -f $failures.Count) -ForegroundColor Red
    foreach ($item in $failures) { Write-Host ('  - ' + $item) }
    exit 1
}
Write-Host 'M6a VERIFY PASSED' -ForegroundColor Green
exit 0
