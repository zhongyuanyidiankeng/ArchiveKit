<#
.SYNOPSIS
    Check preconditions for an isolated current-user NSIS test. Only -Run
    installs the local build, verifies its Explorer commands and uninstalls it.
    -Run -Actions also launches real mini windows and checks menu toggling.
#>
[CmdletBinding()]
param([switch]$Run, [switch]$Actions)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$config = Get-Content -LiteralPath (Join-Path $root 'apps/desktop/src-tauri/tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$release = Join-Path $root 'target/release'
$desktop = Join-Path $release 'archivekit-desktop.exe'
$setup = Join-Path $release "bundle/nsis/ArchiveKit_$($config.version)_x64-setup.exe"
$work = Join-Path $root ('.tmp\安装 test ' + [guid]::NewGuid().ToString('N'))
$exe = Join-Path $work 'archivekit-desktop.exe'
$uninstaller = Join-Path $work 'uninstall.exe'
$uninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\ArchiveKit'
$productKey = 'Software\archivekit\ArchiveKit'
$hkcu = [Microsoft.Win32.Registry]::CurrentUser
$menus = [ordered]@{}
foreach ($ext in 'zip','7z','rar','tar','gz','tgz') {
    $menus["Software\Classes\SystemFileAssociations\.$ext\shell\ArchiveKit"] = @('open','extract-here','extract-folder','extract-dialog')
}
foreach ($class in '*','Directory') {
    $menus["Software\Classes\$class\shell\ArchiveKit"] = @('compress-dialog','compress-quick','compress-quick-7z')
}
function Get-MenuParentState {
    $parents = @{}
    foreach ($name in $menus.Keys) {
        $path = $name.Substring(0, $name.LastIndexOf('\'))
        while ($path -ne 'Software\Classes') {
            if ($parents.ContainsKey($path)) { break }
            $key = $hkcu.OpenSubKey($path)
            $parents[$path] = $null -ne $key
            if ($key) { $key.Dispose() }
            $path = $path.Substring(0, $path.LastIndexOf('\'))
        }
    }
    return $parents
}
function Assert-MenuParents {
    $after = Get-MenuParentState
    foreach ($path in $before.Keys) {
        if ($before[$path] -ne $after[$path]) { throw "Menu ancestor presence changed: $path" }
    }
    Write-Output "Verified $($before.Count) menu ancestor paths"
}
function Assert-CleanInstallation {
    foreach ($name in @($menus.Keys) + @($uninstallKey,$productKey)) {
        $key = $hkcu.OpenSubKey($name)
        if ($key) { $key.Dispose(); throw "ArchiveKit registry entry already present: $name" }
    }
    $runKey = $hkcu.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run')
    if ($runKey) {
        try { if ($null -ne $runKey.GetValue('ArchiveKit')) { throw 'Autostart already present' } }
        finally { $runKey.Dispose() }
    }
    foreach ($folder in 'DesktopDirectory','Programs') {
        $link = Join-Path ([Environment]::GetFolderPath($folder)) 'ArchiveKit.lnk'
        if (Test-Path -LiteralPath $link) { throw "Shortcut already present: $link" }
    }
    if (Get-Process -Name 'archivekit-desktop' -ErrorAction SilentlyContinue) { throw 'ArchiveKit is running' }
}
function Test-RegisteredCommands {
    $count = 0
    foreach ($name in $menus.Keys) {
        $key = $hkcu.OpenSubKey($name)
        if (!$key) { throw "Missing $name" }
        try {
            if ($key.GetValue('ArchiveKitOwner') -ne $config.identifier -or $key.GetValue('ArchiveKitExecutable') -ne $exe) {
                throw "Unexpected menu owner: $name"
            }
            if ($key.GetValue('MUIVerb') -ne 'ArchiveKit' -or $key.GetValue('Icon') -ne ('"{0}",0' -f $exe) -or
                $null -eq $key.GetValue('SubCommands') -or $key.GetValue('SubCommands') -ne '') {
                throw "Invalid menu metadata: $name"
            }
            $verbs = $menus[$name]
            $shell = $key.OpenSubKey('shell')
            if (!$shell) { throw "Missing verbs: $name" }
            try { if ($shell.SubKeyCount -ne $verbs.Count) { throw "Unexpected verb count: $name" } }
            finally { $shell.Dispose() }
            for ($i = 0; $i -lt $verbs.Count; $i++) {
                $verb = $verbs[$i]
                $cmd = $key.OpenSubKey(('shell\{0:D2}-{1}\command' -f $i,$verb))
                if (!$cmd) { throw "Missing command: $name $verb" }
                try {
                    if ($cmd.GetValue('') -ne ('"{0}" --{1} "%1"' -f $exe,$verb)) { throw "Invalid command: $name $verb" }
                    $count++
                } finally { $cmd.Dispose() }
            }
        } finally { $key.Dispose() }
    }
    if ($count -ne 30) { throw "Expected 30 commands, got $count" }
    Write-Output "Verified $($menus.Count) Explorer roots and $count commands"
}
if ($Actions -and !$Run) { throw 'Use -Run -Actions to launch tests' }
if (![Environment]::Is64BitProcess) { throw 'Requires 64-bit PowerShell' }
Assert-CleanInstallation
node (Join-Path $root 'scripts/verify-m7c.mjs') --installer
if ($LASTEXITCODE -ne 0) { throw 'Installer verification failed' }
if (!$Run) { Write-Output 'Preflight passed, no installation requested'; return }
if (Test-Path -LiteralPath $work) { throw 'Test directory already exists' }
$before = Get-MenuParentState
$hash = (Get-FileHash -LiteralPath $desktop).Hash
Write-Output "Temporary installation: $work"
$process = Start-Process -FilePath $setup -ArgumentList "/S /NS /D=$work" -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "Installer exited with $($process.ExitCode)" }
if (!(Test-Path -LiteralPath $uninstaller -PathType Leaf)) { throw 'Missing test uninstaller' }
try {
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $hash) { throw 'Installed payload differs from release EXE' }
    $key = $hkcu.OpenSubKey($uninstallKey)
    if (!$key) { throw 'Missing uninstall registry entry' }
    try {
        if ($key.GetValue('DisplayVersion') -ne $config.version -or $key.GetValue('InstallLocation').Trim('"') -ne $work) {
            throw 'Incorrect installed version or path'
        }
    } finally { $key.Dispose() }
    Test-RegisteredCommands
    Write-Output "Installed payload SHA256 $hash"
    if ($Actions) {
        foreach ($flag in '--register-shell','--unregister-shell','--register-shell') {
            $toggle = Start-Process -FilePath $exe -ArgumentList $flag -WindowStyle Hidden -Wait -PassThru
            if ($toggle.ExitCode -ne 0) { throw "Failed to toggle menus: $flag" }
            if ($flag -eq '--unregister-shell') {
                foreach ($name in $menus.Keys) {
                    $menu = $hkcu.OpenSubKey($name)
                    if ($menu) { $menu.Dispose(); throw "Menu left behind: $name" }
                }
                Assert-MenuParents
            } else { Test-RegisteredCommands }
        }
        & (Join-Path $PSScriptRoot 'verify-shell-actions.ps1') -Desktop $exe -Run
    }
} finally {
    $process = Start-Process -FilePath $uninstaller -ArgumentList '/S' -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "Uninstaller exited with $($process.ExitCode)" }
    Assert-CleanInstallation
    Assert-MenuParents
}
if (Test-Path -LiteralPath $work) { throw "Installation directory left behind: $work" }
Write-Output 'M7C INSTALL / UNINSTALL PASSED'
