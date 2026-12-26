<#
.SYNOPSIS
    前端颜色门禁：禁止在 apps/desktop/src 中硬编码颜色 / 渐变。
.DESCRIPTION
    扫描 apps/desktop/src/**/*.{vue,css}（排除 styles/tokens.css）：
    出现 #rgb / #rrggbb（含 4、8 位写法）、rgb( / rgba(、hsl( / hsla(、linear-gradient 即失败（exit 1）。
    通过时输出 COLOR GATE PASSED（exit 0）。
    -SourceRoot 仅供验收脚本做负样例自测，日常请勿传参。
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check-colors.ps1
#>
[CmdletBinding()]
param(
    [string]$SourceRoot = ''
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot

if ([string]::IsNullOrWhiteSpace($SourceRoot)) {
    $SourceRoot = Join-Path $RepoRoot 'apps/desktop/src'
}
if (-not (Test-Path -LiteralPath $SourceRoot)) {
    Write-Host ('ERROR: 扫描目录不存在: ' + $SourceRoot) -ForegroundColor Red
    exit 1
}

$resolvedSource = [System.IO.Path]::GetFullPath($SourceRoot)
$tokensFile = [System.IO.Path]::GetFullPath((Join-Path $RepoRoot 'apps/desktop/src/styles/tokens.css'))

$rules = @(
    @{ Name = 'hex';      Pattern = '(?<![0-9A-Za-z_-])#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})(?![0-9A-Za-z_-])' },
    @{ Name = 'rgb';      Pattern = '(?<![A-Za-z0-9_-])rgba?\s*\(' },
    @{ Name = 'hsl';      Pattern = '(?<![A-Za-z0-9_-])hsla?\s*\(' },
    @{ Name = 'gradient'; Pattern = '(?<![A-Za-z0-9_-])linear-gradient\s*\(' }
)

$files = @(Get-ChildItem -LiteralPath $resolvedSource -Recurse -File -ErrorAction Stop | Where-Object {
    ($_.Extension -ieq '.vue' -or $_.Extension -ieq '.css') -and
    ([System.IO.Path]::GetFullPath($_.FullName) -ne $tokensFile)
})

$violations = New-Object System.Collections.Generic.List[string]

foreach ($file in $files) {
    $lines = @(Get-Content -LiteralPath $file.FullName -Encoding UTF8)
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        if ($null -eq $line) { continue }
        foreach ($rule in $rules) {
            $m = [regex]::Match($line, $rule.Pattern)
            if ($m.Success) {
                $relative = $file.FullName
                if ($relative.StartsWith($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
                    $relative = $relative.Substring($RepoRoot.Length).TrimStart('\', '/')
                }
                $violations.Add(('{0}:{1} [{2}] {3}' -f $relative, ($i + 1), $rule.Name, $m.Value.Trim()))
            }
        }
    }
}

if ($violations.Count -gt 0) {
    Write-Host ('COLOR GATE FAILED: {0} violation(s) in {1} file(s)' -f $violations.Count, $files.Count) -ForegroundColor Red
    foreach ($v in $violations) { Write-Host ('  ' + $v) }
    Write-Host '只允许在 apps/desktop/src/styles/tokens.css 中定义颜色；其余文件必须引用 var(--*)。'
    exit 1
}

Write-Host ('COLOR GATE PASSED ({0} files scanned)' -f $files.Count) -ForegroundColor Green
exit 0
