<#
.SYNOPSIS
    M2b 外部互通验收：用本机系统/第三方解压引擎验证 ac-engine 的 ZIP 产出。
.DESCRIPTION
    本机没有 7-Zip，脚本用下列独立读者交叉验证（任一失败 -> exit 1）：
      1) Expand-Archive（.NET System.IO.Compression，资源管理器 ZIP 引擎族）
      2) Python 标准库 zipfile（独立实现；逐条目 CRC + 内容 SHA-256 + UTF-8 标志）
      3) tar.exe（bsdtar/libarchive）列目录
      4) WinRAR.exe（本机真实第三方解压引擎；唯一能验 AES-256 的工具）
    产出 plain.zip / max.zip / aes256.zip 后逐文件 SHA-256 比对源目录树。
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-zip-write.ps1
#>
[CmdletBinding()]
param(
    [string]$WorkDir = '.tmp/verify/zip-write',
    [string]$Password = 's3cret',
    [int]$BigFileMiB = 11
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$script:Failures = New-Object System.Collections.Generic.List[string]

function Resolve-Tool {
    param([string]$Name)
    $cmd = Get-Command ($Name + '.cmd') -ErrorAction SilentlyContinue
    if (-not $cmd) { $cmd = Get-Command ($Name + '.exe') -ErrorAction SilentlyContinue }
    if (-not $cmd -and $Name -eq 'python') {
        $cmd = Get-Command 'python.exe' -ErrorAction SilentlyContinue
    }
    if (-not $cmd) {
        Write-Host ('ERROR: 找不到 {0}，请确认已安装且在当前 PATH 中。' -f $Name) -ForegroundColor Red
        exit 1
    }
    return $cmd.Source
}

function Add-Failure {
    param([string]$Message)
    $script:Failures.Add($Message) | Out-Null
    Write-Host ('  FAIL: ' + $Message) -ForegroundColor Red
}

function Add-Ok {
    param([string]$Message)
    Write-Host ('  ok: ' + $Message) -ForegroundColor Green
}

function Get-TreeSnapshot {
    param([string]$Dir)
    $files = @{}
    $dirs = New-Object System.Collections.Generic.List[string]
    if (Test-Path -LiteralPath $Dir) {
        $Dir = (Resolve-Path -LiteralPath $Dir).Path
        Get-ChildItem -LiteralPath $Dir -Recurse -Force | ForEach-Object {
            $rel = $_.FullName.Substring($Dir.Length).TrimStart('\', '/') -replace '\\', '/'
            if ($_.PSIsContainer) {
                $dirs.Add($rel) | Out-Null
            } else {
                $files[$rel] = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
            }
        }
    }
    return @{ Files = $files; Dirs = $dirs }
}

function Compare-Tree {
    param([string]$Expected, [string]$Actual, [string]$Label)
    $expectedTree = Get-TreeSnapshot $Expected
    $actualTree = Get-TreeSnapshot $Actual
    $missing = @($expectedTree.Files.Keys | Where-Object { -not $actualTree.Files.ContainsKey($_) })
    $extra = @($actualTree.Files.Keys | Where-Object { -not $expectedTree.Files.ContainsKey($_) })
    $differ = @($expectedTree.Files.Keys | Where-Object {
        $actualTree.Files.ContainsKey($_) -and $actualTree.Files[$_] -ne $expectedTree.Files[$_]
    })
    $missingDirs = @($expectedTree.Dirs | Where-Object { $actualTree.Dirs -notcontains $_ })
    if ($missing.Count -or $extra.Count -or $differ.Count -or $missingDirs.Count) {
        Add-Failure ("{0}: missing=[{1}] extra=[{2}] hash-mismatch=[{3}] missing-dirs=[{4}]" -f $Label, ($missing -join ','), ($extra -join ','), ($differ -join ','), ($missingDirs -join ','))
    } else {
        Add-Ok ("{0}: {1} files + {2} dirs match (SHA-256)" -f $Label, $expectedTree.Files.Count, $expectedTree.Dirs.Count)
    }
}

$CargoExe = Resolve-Tool 'cargo'
$PythonExe = Resolve-Tool 'python'
$TarExe = Join-Path $env:SystemRoot 'System32\tar.exe'
$script:WinRar = @(
    'C:\Program Files\WinRAR\WinRAR.exe',
    'C:\Program Files (x86)\WinRAR\WinRAR.exe'
) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
$script:SourceDir = $null

function Invoke-Create {
    param([string]$Dest, [string]$Level = 'normal', [string]$Password)
    $cargoArgs = @('run', '-q', '-p', 'ac-engine', '--example', 'zip_write_sample', '--offline', '--', $script:SourceDir, $Dest, $Level)
    if ($Password) { $cargoArgs += $Password }
    & $CargoExe @cargoArgs | Out-Null
    if ($LASTEXITCODE -ne 0) { throw ("zip_write_sample exited {0} for {1}" -f $LASTEXITCODE, $Dest) }
    if (-not (Test-Path -LiteralPath $Dest)) { throw ("archive was not created: {0}" -f $Dest) }
    Add-Ok ("created {0} ({1} bytes)" -f (Split-Path -Leaf $Dest), (Get-Item -LiteralPath $Dest).Length)
}

function Expand-WithWinRar {
    param([string]$Archive, [string]$Dest, [string]$Password)
    if (Test-Path -LiteralPath $Dest) { Remove-Item -LiteralPath $Dest -Recurse -Force }
    $rarArgs = @('x', '-ibck', '-y')
    if ($Password) { $rarArgs += ('-p' + $Password) }
    $rarArgs += $Archive
    $rarArgs += ($Dest + '\')
    $process = Start-Process -FilePath $script:WinRar -ArgumentList $rarArgs -WindowStyle Hidden -Wait -PassThru
    return $process.ExitCode
}

Push-Location $Root
try {
    Write-Host ('[verify] workdir: {0}' -f $WorkDir) -ForegroundColor Cyan
    if (Test-Path -LiteralPath $WorkDir) { Remove-Item -LiteralPath $WorkDir -Recurse -Force }
    $PayloadRoot = Join-Path $WorkDir 'payload'
    $script:SourceDir = $PayloadRoot
    New-Item -ItemType Directory -Force -Path (Join-Path $PayloadRoot '中文目录\深层\子层'), (Join-Path $PayloadRoot '中文目录\空目录') | Out-Null
    Set-Content -LiteralPath (Join-Path $PayloadRoot '中文目录\说明.txt') -Value 'ArchiveKit 中文往返测试' -Encoding UTF8
    Set-Content -LiteralPath (Join-Path $PayloadRoot '中文目录\深层\子层\深层.txt') -Value ('deep ' * 400) -Encoding UTF8
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    $big = New-Object byte[] ($BigFileMiB * 1MB + 17)
    $rng.GetBytes($big)
    [System.IO.File]::WriteAllBytes((Join-Path $PayloadRoot '大文件.bin'), $big)
    $jpg = New-Object byte[] (256KB)
    $rng.GetBytes($jpg)
    [System.IO.File]::WriteAllBytes((Join-Path $PayloadRoot 'sample.jpg'), $jpg)

    $PlainZip = Join-Path $WorkDir 'plain.zip'
    $MaxZip = Join-Path $WorkDir 'max.zip'
    $AesZip = Join-Path $WorkDir 'aes256.zip'
    Invoke-Create $PlainZip 'normal'
    Invoke-Create $MaxZip 'max'
    Invoke-Create $AesZip 'normal' $Password

    # 1) Windows built-in (Explorer-family) engine
    Write-Host '[verify] Expand-Archive (Windows .NET, Explorer engine family)' -ForegroundColor Cyan
    $expandDir = Join-Path $WorkDir 'x-expand'
    Expand-Archive -LiteralPath $PlainZip -DestinationPath $expandDir -Force
    Compare-Tree $PayloadRoot (Join-Path $expandDir 'payload') 'Expand-Archive'

    # 2) Python stdlib zipfile
    Write-Host '[verify] python zipfile (independent implementation)' -ForegroundColor Cyan
    & $PythonExe (Join-Path $Root 'scripts\verify-zip-write.py') $PlainZip $PayloadRoot
    if ($LASTEXITCODE -ne 0) { Add-Failure 'python zipfile verification failed' }

    # 3) bsdtar listing
    Write-Host '[verify] tar.exe (bsdtar/libarchive) listing' -ForegroundColor Cyan
    $listing = & $TarExe -tf $PlainZip
    if ($LASTEXITCODE -ne 0) {
        Add-Failure 'tar.exe could not list the archive'
    } elseif (-not (($listing -join "`n") -match 'payload/sample\.jpg')) {
        Add-Failure 'tar.exe listing is missing payload/sample.jpg'
    } else {
        Add-Ok ('tar.exe listed {0} entries' -f @($listing).Count)
    }

    # 4) WinRAR: plain, AES-256 with password, AES-256 with wrong password
    if ($script:WinRar) {
        Write-Host ('[verify] WinRAR ({0})' -f $script:WinRar) -ForegroundColor Cyan
        $rarPlain = Join-Path $WorkDir 'x-winrar-plain'
        $code = Expand-WithWinRar -Archive $PlainZip -Dest $rarPlain
        if ($code -ne 0) {
            Add-Failure ("WinRAR failed on plain.zip (exit {0})" -f $code)
        } else {
            Compare-Tree $PayloadRoot (Join-Path $rarPlain 'payload') 'WinRAR plain'
        }

        $rarAes = Join-Path $WorkDir 'x-winrar-aes'
        $code = Expand-WithWinRar -Archive $AesZip -Dest $rarAes -Password $Password
        if ($code -ne 0) {
            Add-Failure ("WinRAR failed on AES-256 archive with the correct password (exit {0})" -f $code)
        } else {
            Compare-Tree $PayloadRoot (Join-Path $rarAes 'payload') 'WinRAR AES-256'
        }

        $rarWrong = Join-Path $WorkDir 'x-winrar-wrong'
        $code = Expand-WithWinRar -Archive $AesZip -Dest $rarWrong -Password 'definitely-wrong'
        $wrongFiles = @(Get-ChildItem -LiteralPath $rarWrong -Recurse -File -ErrorAction SilentlyContinue)
        if ($code -eq 0) {
            Add-Failure 'WinRAR accepted a wrong password'
        } elseif ($wrongFiles.Count -ne 0) {
            Add-Failure ("wrong password left {0} files behind" -f $wrongFiles.Count)
        } else {
            Add-Ok ("WinRAR rejected the wrong password (exit {0}), no files written" -f $code)
        }
    } else {
        Write-Host '[verify] SKIP: WinRAR not installed (AES-256 external check unavailable)' -ForegroundColor Yellow
    }

    # 5) max level must beat normal on this payload
    $plainSize = (Get-Item -LiteralPath $PlainZip).Length
    $maxSize = (Get-Item -LiteralPath $MaxZip).Length
    if ($maxSize -lt $plainSize) {
        Add-Ok ("max level smaller than normal: {0} < {1} bytes" -f $maxSize, $plainSize)
    } else {
        Add-Failure ("max level not smaller: {0} >= {1} bytes" -f $maxSize, $plainSize)
    }
} catch {
    Add-Failure ('fatal: ' + $_.Exception.Message)
} finally {
    Pop-Location
}

if ($script:Failures.Count -gt 0) {
    Write-Host ('ZIP WRITE VERIFY: FAIL ({0} problems)' -f $script:Failures.Count) -ForegroundColor Red
    $script:Failures | ForEach-Object { Write-Host (' - ' + $_) -ForegroundColor Red }
    exit 1
}
Write-Host 'ZIP WRITE VERIFY: PASS' -ForegroundColor Green
exit 0

