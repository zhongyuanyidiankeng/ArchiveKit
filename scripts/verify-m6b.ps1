<#
.SYNOPSIS
    M6b 验收脚本：hash 路由 / Pinia stores / 四个主页面 + MiniProgress / i18n / mock 后端。
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Continue'
$RepoRoot = Split-Path -Parent $PSScriptRoot
$Src = Join-Path $RepoRoot 'apps/desktop/src'
$failures = New-Object System.Collections.Generic.List[string]

function Add-Failure { param([string]$Message) $script:failures.Add($Message) }

function Read-Text {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-Content -Raw -Encoding UTF8 -LiteralPath $Path)
}

function Assert-Match {
    param([string]$Text, [string]$Pattern, [string]$Label)
    if ($null -eq $Text) { Add-Failure ('缺少内容: ' + $Label); return }
    if ($Text -notmatch $Pattern) { Add-Failure ($Label + ' 未匹配 /' + $Pattern + '/') }
}

# ---------- 1. 必需文件 ----------
$required = @(
    'stores/tasks.ts', 'stores/archive.ts', 'stores/settings.ts',
    'views/Home.vue', 'views/Archive.vue', 'views/Tasks.vue', 'views/Settings.vue', 'views/MiniProgress.vue',
    'components/CompressDrawer.vue', 'components/TaskCard.vue', 'components/ui/Popover.vue',
    'lib/magic.ts', 'lib/archive-logic.ts', 'lib/format.ts', 'lib/debounce.ts',
    'api/mock.ts', 'i18n/zh-CN.ts', 'i18n/en.ts'
)
foreach ($rel in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $Src $rel))) { Add-Failure ('缺少文件: src/' + $rel) }
}

# ---------- 2. hash 路由 ----------
$main = Read-Text (Join-Path $Src 'main.ts')
if ($null -eq $main) { Add-Failure '缺少 main.ts' }
else {
    Assert-Match $main 'createWebHashHistory' 'main.ts 必须使用 hash 路由'
    if ($main -match '(?<!Hash)\bcreateWebHistory\b') { Add-Failure 'main.ts 不得使用 history 模式' }
    foreach ($name in @('home', 'archive', 'tasks', 'settings', 'mini')) {
        Assert-Match $main ("name:\s*'" + $name + "'") ('main.ts 缺少路由 ' + $name)
    }
    foreach ($path in @('/', '/archive', '/tasks', '/settings', '/mini')) {
        Assert-Match $main ("path:\s*'" + [regex]::Escape($path) + "'") ('main.ts 缺少路由路径 ' + $path)
    }
}

# ---------- 3. Pinia stores ----------
$archiveStore = Read-Text (Join-Path $Src 'stores/archive.ts')
if ($null -ne $archiveStore) {
    foreach ($needle in @("defineStore('archive'", 'backend.openArchive', 'appliedQuery', 'currentDir', 'encoding', 'looksLikeMojibake', 'enterDir', 'applyQuery')) {
        if ($archiveStore -notmatch [regex]::Escape($needle)) { Add-Failure ('stores/archive.ts 缺少 ' + $needle) }
    }
    if ($archiveStore -notmatch 'markRaw') { Add-Failure 'stores/archive.ts 应对 10 万条目使用 markRaw 避免深层响应式' }
}
$tasksStore = Read-Text (Join-Path $Src 'stores/tasks.ts')
if ($null -ne $tasksStore) {
    foreach ($needle in @("defineStore('tasks'", 'TaskEvent', 'backend.startExtract', 'backend.startCompress', 'cancelTask', 'openFolder', 'needPassword', 'etaSec')) {
        if ($tasksStore -notmatch [regex]::Escape($needle)) { Add-Failure ('stores/tasks.ts 缺少 ' + $needle) }
    }
}
$settingsStore = Read-Text (Join-Path $Src 'stores/settings.ts')
if ($null -ne $settingsStore) {
    foreach ($needle in @("defineStore('settings'", 'backend.getSettings', 'backend.saveSettings', 'restoreTheme', 'setTheme', 'setLanguage', 'extractTarget', 'customDir', 'intoFolder', 'overwrite', 'openFolderAfter', 'theme', 'language', 'shellMenu', 'autoCloseMini', 'recent')) {
        if ($settingsStore -notmatch [regex]::Escape($needle)) { Add-Failure ('stores/settings.ts 缺少 ' + $needle) }
    }
    if ($settingsStore -notmatch 'slice\(0,\s*8\)') { Add-Failure 'stores/settings.ts 最近记录必须限制为最多 8 条' }
}

# ---------- 4. 页面 ----------
$homeView = Read-Text (Join-Path $Src 'views/Home.vue')
if ($null -ne $homeView) {
    Assert-Match $homeView '@drop' 'Home.vue 缺少拖放事件 @drop'
    Assert-Match $homeView '@dragover' 'Home.vue 缺少 @dragover'
    Assert-Match $homeView 'type="file"' 'Home.vue 缺少文件选择 input'
    Assert-Match $homeView 'border[^;]*dashed' 'Home.vue 拖放区必须是虚线边框'
    Assert-Match $homeView 'border-radius' 'Home.vue 拖放区必须有圆角'
    Assert-Match $homeView 'detectArchiveFormat' 'Home.vue 必须按魔数分流'
    Assert-Match $homeView 'CompressDrawer' 'Home.vue 必须使用新建压缩 Drawer'
    Assert-Match $homeView 'recent' 'Home.vue 缺少最近打开列表'
    Assert-Match $homeView "name:\s*'archive'" 'Home.vue 打开压缩包后必须路由到 archive'
}

$archive = Read-Text (Join-Path $Src 'views/Archive.vue')
if ($null -ne $archive) {
    foreach ($needle in @('useVirtualizer', '@tanstack/vue-virtual', 'estimateSize', 'Badge', 'Input', 'Popover', 'SegmentedControl', 'SEARCH_DEBOUNCE_MS', 'applyQuery', 'suspectMojibake', 'mojibake', 'breadcrumb', 'resolveExtractDest', 'startExtract')) {
        if ($archive -notmatch [regex]::Escape($needle)) { Add-Failure ('Archive.vue 缺少 ' + $needle) }
    }
    if ($archive -notmatch 'estimateSize\s*:\s*\(\)\s*=>\s*36') { Add-Failure 'Archive.vue 虚拟滚动行高必须为 36' }
    if ($archive -notmatch 'height:\s*36px') { Add-Failure 'Archive.vue 行高 CSS 必须为 36px' }
    if ($archive -notmatch "t\('archive\.extractAll'\)") { Add-Failure 'Archive.vue 主按钮必须走 t(archive.extractAll)' }
}

$tasksView = Read-Text (Join-Path $Src 'views/Tasks.vue')
$taskCard = Read-Text (Join-Path $Src 'components/TaskCard.vue')
if ($null -ne $tasksView) {
    foreach ($needle in @('TaskCard', 'EmptyState', 'tasks.')) {
        if ($tasksView -notmatch [regex]::Escape($needle)) { Add-Failure ('Tasks.vue 缺少 ' + $needle) }
    }
}
if ($null -ne $taskCard) {
    foreach ($needle in @('Progress', 'tasks.speed', 'tasks.eta', 'tasks.openFolder', 'tasks.cancel', 'formatBytes', 'formatDuration', 'etaSec')) {
        if ($taskCard -notmatch [regex]::Escape($needle)) { Add-Failure ('TaskCard.vue 缺少 ' + $needle) }
    }
}

$settingsView = Read-Text (Join-Path $Src 'views/Settings.vue')
if ($null -ne $settingsView) {
    foreach ($needle in @('extractTarget', 'customDir', 'intoFolder', 'overwrite', 'openFolderAfter', 'theme', 'language', 'shellMenu', 'autoCloseMini', 'SegmentedControl', 'Switch', 'Input', 'backend.pickDirectory', 'settings.')) {
        if ($settingsView -notmatch [regex]::Escape($needle)) { Add-Failure ('Settings.vue 缺少 ' + $needle) }
    }
}

$mini = Read-Text (Join-Path $Src 'views/MiniProgress.vue')
if ($null -ne $mini) {
    foreach ($needle in @('420px', '180px', 'autoCloseMini', 'MINI_AUTO_CLOSE_MS', 'backend.closeMiniWindow', 'setTimeout', 'shouldCloseMini', 'backend.attachActiveTask', 'backend.retryMini', 'TaskCard')) {
        if ($mini -notmatch [regex]::Escape($needle)) { Add-Failure ('MiniProgress.vue 缺少 ' + $needle) }
    }
}

# ---------- 5. 组件 ----------
$popover = Read-Text (Join-Path $Src 'components/ui/Popover.vue')
if ($null -ne $popover) {
    foreach ($needle in @('reka-ui', 'PopoverRoot', 'PopoverTrigger', 'PopoverContent', 'PopoverPortal')) {
        if ($popover -notmatch [regex]::Escape($needle)) { Add-Failure ('components/ui/Popover.vue 缺少 ' + $needle) }
    }
}
$uiIndex = Read-Text (Join-Path $Src 'components/ui/index.ts')
if ($null -eq $uiIndex -or $uiIndex -notmatch '\bPopover\b') { Add-Failure 'components/ui/index.ts 未导出 Popover' }

$drawer = Read-Text (Join-Path $Src 'components/CompressDrawer.vue')
if ($null -ne $drawer) {
    foreach ($needle in @('Drawer', 'Chip', 'SegmentedControl', 'Switch', 'Input', 'Button', 'encryptNames', 'password', 'level', 'slice(0, 6)')) {
        if ($drawer -notmatch [regex]::Escape($needle)) { Add-Failure ('CompressDrawer.vue 缺少 ' + $needle) }
    }
}

# ---------- 6. mock 文本特征 ----------
$mockText = Read-Text (Join-Path $Src 'api/mock.ts')
if ($null -ne $mockText) {
    foreach ($needle in @('generateEntriesMock', '100000', 'setTimeout', 'startExtractMock', 'startCompressMock', 'archiveError', 'taskScenario', 'needPassword')) {
        if ($mockText -notmatch [regex]::Escape($needle)) { Add-Failure ('api/mock.ts 缺少 ' + $needle) }
    }
}

# ---------- 7. 动效时长 150–200ms（复核） ----------
$styleFiles = @(Get-ChildItem -LiteralPath $Src -Recurse -File | Where-Object { ($_.Extension -ieq '.vue' -or $_.Extension -ieq '.css') -and ($_.Name -ine 'tokens.css') })
foreach ($f in $styleFiles) {
    $text = Get-Content -Raw -Encoding UTF8 -LiteralPath $f.FullName
    foreach ($m in [regex]::Matches($text, '(?<![\d.])(\d+(?:\.\d+)?)ms\b')) {
        $ms = [double]::Parse($m.Groups[1].Value, [System.Globalization.CultureInfo]::InvariantCulture)
        if ($ms -lt 150 -or $ms -gt 200) { Add-Failure ('动效时长越界 (' + $ms + 'ms): ' + $f.FullName) }
    }
}

# ---------- 8. 颜色门禁 ----------
$checkColors = Join-Path $PSScriptRoot 'check-colors.ps1'
if (Test-Path -LiteralPath $checkColors) {
    $colorOut = & powershell -NoProfile -ExecutionPolicy Bypass -File $checkColors 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { Add-Failure ('颜色门禁失败: ' + $colorOut.Trim()) }
    else { Write-Host ('[colors] ' + $colorOut.Trim()) -ForegroundColor DarkGray }
} else { Add-Failure '缺少 scripts/check-colors.ps1' }

# ---------- 9. 逻辑单测（Node） ----------
$nodeExe = Get-Command 'node.exe' -ErrorAction SilentlyContinue
if (-not $nodeExe) { Add-Failure '找不到 node，无法运行 M6b 逻辑单测' }
else {
    $logicTest = Join-Path $PSScriptRoot 'verify-m6b-logic.mjs'
    $out = & $nodeExe.Source $logicTest 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { Add-Failure ('M6b 逻辑单测失败: ' + $out.Trim()) }
    else { Write-Host ('[logic] ' + $out.Trim()) -ForegroundColor DarkGray }
}

if ($failures.Count -gt 0) {
    Write-Host ('M6b VERIFY FAILED: {0} issue(s)' -f $failures.Count) -ForegroundColor Red
    foreach ($item in $failures) { Write-Host ('  - ' + $item) }
    exit 1
}
Write-Host 'M6b VERIFY PASSED' -ForegroundColor Green
exit 0
