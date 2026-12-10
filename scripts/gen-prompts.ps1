# 生成 docs/prompts/ready/*.md（每个会话一份可直接粘贴的完整提示词）
# 用法：powershell -NoProfile -File scripts/gen-prompts.ps1
# 改规则只需改 docs/prompts/00-common.md 或各里程碑 md，然后重跑本脚本。

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$promptDir = Join-Path $root 'docs\prompts'
$readyDir = Join-Path $promptDir 'ready'
New-Item -ItemType Directory -Force -Path $readyDir | Out-Null
$enc = New-Object System.Text.UTF8Encoding($false)
$common = Get-Content (Join-Path $promptDir '00-common.md') -Raw -Encoding UTF8

function Demote([string]$text) {
  $out = New-Object System.Collections.Generic.List[string]
  $inFence = $false
  foreach ($line in ($text -split "`r?`n")) {
    if ($line -match '^\s*```') { $inFence = -not $inFence; $out.Add($line); continue }
    if (-not $inFence -and $line -match '^#{1,5}\s') { $out.Add('#' + $line) } else { $out.Add($line) }
  }
  return ($out -join "`n")
}

function Get-Chunk([string]$file, [string]$marker) {
  $raw = Get-Content (Join-Path $promptDir $file) -Raw -Encoding UTF8
  $parts = [regex]::Split($raw, '(?m)^## §')
  foreach ($p in $parts) {
    if ($p.StartsWith($marker)) {
      $lines = ($p -split "`r?`n") | Where-Object { $_.TrimEnd() -ne '---' }
      return ("## §" + ($lines -join "`n")).TrimEnd()
    }
  }
  throw "chunk not found: $file / $marker"
}

function Build([string]$phase, [string]$sections, [string]$file, [string]$body) {
  $h = [regex]::Replace($common, '^# .*\r?\n\r?\n', '')
  $h = $h -replace '(?m)^4\. `docs/prompts/<Mx>\.md`.*$', ('4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/' + $file + '`）。')
  $h = $h.Replace('<Mx>', $phase).Replace('<指定章节>', $sections)
  $h = Demote $h.Trim()

  $lines = $body.Trim() -split "`r?`n"
  $title = ($lines[0] -replace '^#+\s*', '').Trim() -replace '^§', ''
  $rest = ''
  if ($lines.Count -gt 1) { $rest = (($lines[1..($lines.Count-1)]) -join "`n").Trim() }
  $rest = Demote $rest

  return ("# 会话提示词：" + $phase + "`n`n## 一、通用规则`n`n" + $h + "`n`n---`n`n## 二、任务书 · " + $title + "`n`n" + $rest + "`n")
}

$sessions = @()
$sessions += @{ f='S0-M0.md';    p='M0（脚手架）';                                                            s='§2、§3、§4、§9 里程碑表里 M0 那一行';                         b=(Get-Content (Join-Path $promptDir 'M0.md') -Raw -Encoding UTF8) }
$sessions += @{ f='S1-M1.md';    p='M1（引擎核心）';                                                          s='§5.1、§5.3、§5.5';                                            b=(Get-Content (Join-Path $promptDir 'M1.md') -Raw -Encoding UTF8) }
$sessions += @{ f='S2a-M2a.md';  p='M2a（ZIP 读取）｜M2 的第 1/3 步，本次只做这一段';                          s='§5.4 的「ZIP」段、§5.5、§3.2 的 zip 裁剪规则';                b=(Get-Chunk 'M2.md' 'M2a') }
$sessions += @{ f='S2b-M2b.md';  p='M2b（ZIP 写入）｜M2 的第 2/3 步，本次只做这一段';                          s='§5.4 的「ZIP」段、§5.5、§3.2 的 zip 裁剪规则';                b=(Get-Chunk 'M2.md' 'M2b') }
$sessions += @{ f='S2c-M2c.md';  p='M2c（TAR/GZ/TAR.GZ + ac-cli）｜M2 的第 3/3 步，本次只做这一段';            s='§5.4 的「TAR / GZ / TAR.GZ」段、§5.5、§4 的 ac-cli 行';       b=(Get-Chunk 'M2.md' 'M2c') }
$sessions += @{ f='S3-M3.md';    p='M3（7Z）';                                                                s='§5.4 的「7Z」段、§5.5、§3.2 的 sevenz-rust2 裁剪规则';        b=(Get-Content (Join-Path $promptDir 'M3.md') -Raw -Encoding UTF8) }
$sessions += @{ f='S4-M4.md';    p='M4（RAR 只读）';                                                          s='§5.4 的「RAR」段、§3.2 的 unrar 说明';                        b=(Get-Content (Join-Path $promptDir 'M4.md') -Raw -Encoding UTF8) }
$sessions += @{ f='S5a-M6a.md';  p='M6a（UI 组件库 + tokens + 主题）｜M6 的第 1/3 步';                        s='§8.1、§8.2 的框架段';                                         b=(Get-Chunk 'M6.md' 'M6a') }
$sessions += @{ f='S5b-M6b.md';  p='M6b（四个主页面 + store + i18n）｜M6 的第 2/3 步';                        s='§6 契约类型、§8 全文';                                        b=(Get-Chunk 'M6.md' 'M6b') }
$sessions += @{ f='S5c-M6c.md';  p='M6c（虚拟滚动 / 搜索 / 窄屏验收）｜M6 的第 3/3 步';                        s='§8.2、§1 的界面体验行';                                       b=(Get-Chunk 'M6.md' 'M6c') }
$sessions += @{ f='S6-M5.md';    p='M5（主窗口后端合龙）';                                                    s='§6 全文、§7.1、§7.2 的 3 条';                                 b=(Get-Content (Join-Path $promptDir 'M5.md') -Raw -Encoding UTF8) }
$sessions += @{ f='S7a-M7-1.md'; p='M7-1（右键抢跑 + MiniProgress 小窗）';                                    s='§7.2、§1 的启动速度行';                                       b=(Get-Chunk 'M7.md' 'M7-1') }
$sessions += @{ f='S7b-M7-2.md'; p='M7-2（经典右键菜单 HKCU）';                                               s='§7.3 全文';                                                   b=(Get-Chunk 'M7.md' 'M7-2') }
$sessions += @{ f='S7c-M7-3.md'; p='M7-3（NSIS 打包 + 体积/速度基准）';                                       s='§1、§7.3 的安装与卸载、§9 里程碑表里 M7 那一行';              b=(Get-Chunk 'M7.md' 'M7-3') }
$sessions += @{ f='S8-M7b.md';   p='M7b（可选：Win11 IExplorerCommand）';                                     s='§9 里程碑表里 M7b 那一行、§3.1 的 Windows 集成行';            b=(Get-Content (Join-Path $promptDir 'M7b.md') -Raw -Encoding UTF8) }
$sessions += @{ f='S9-M8.md';    p='M8（后续增强，单独立项）';                                                s='§9 里程碑表里 M8 那一行';                                      b=(Get-Content (Join-Path $promptDir 'M8.md') -Raw -Encoding UTF8) }

$all = @()
foreach ($s in $sessions) {
  $txt = Build $s.p $s.s $s.f $s.b
  [System.IO.File]::WriteAllText((Join-Path $readyDir $s.f), $txt, $enc)
  $all += ("`n`n<!-- ########################  以上是会话 " + $s.f + "  ######################## -->`n`n`n" + $txt)
  Write-Host ("ok " + $s.f)
}
[System.IO.File]::WriteAllText((Join-Path $readyDir 'ALL-SESSIONS.md'), (($all -join "") + "`n"), $enc)
Write-Host ("done: " + $sessions.Count + " 份会话提示词 -> docs\prompts\ready\")