<#
.SYNOPSIS
  Installs the classic app 1.0.1 as a user has it, then this build, and checks that the new app
  retires the old one (native/src/takeover.rs) without losing anything of the user's.

.DESCRIPTION
  For a throwaway machine (native.yml's windows-takeover job): it writes to the current user's
  registry, desktop and Start menu. The classic setup is the real one from the 1.0.1 release.

  Usage: native\packaging\windows\test-takeover.ps1 -Setup topify-native-setup.exe
#>
[CmdletBinding()]
param([Parameter(Mandatory = $true)][string]$Setup)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

$failed = $false
function Check([string]$what, [bool]$ok) {
    if ($ok) { Write-Host "ok    $what" } else { Write-Host "::error::$what"; $script:failed = $true }
}
function Run([string]$exe, [string[]]$arguments) {
    # Waits, which PowerShell does not do by itself for an app with no console.
    $p = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru
    if (-not $p.WaitForExit(180000)) { $p.Kill(); throw "$exe did not finish" }
    return $p.ExitCode
}
$shell = New-Object -ComObject WScript.Shell
function Target([string]$link) { return $shell.CreateShortcut($link).TargetPath }
function AppId([string]$link) {
    $folder = (New-Object -ComObject Shell.Application).Namespace((Split-Path $link))
    return $folder.ParseName((Split-Path $link -Leaf)).ExtendedProperty('System.AppUserModel.ID')
}

# What a topify:// link starts, a Listen Together invite's.
function LinkCommand { return (Get-ItemProperty 'HKCU:\Software\Classes\topify\shell\open\command').'(default)' }

$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\topify'
$old = "$env:LOCALAPPDATA\topify\topify-app.exe"
$new = "$env:LOCALAPPDATA\Programs\Topify Native\topify-native.exe"
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'topify.lnk'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'topify.lnk'
$pin = "$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\My music.lnk"
$profileFile = "$env:APPDATA\com.kreskon.topify\takeover-test.txt"

# The classic app with everything a user may have: launch at login, a profile, a desktop shortcut
# and a pinned button they renamed.
$classic = Join-Path $env:RUNNER_TEMP 'topify-classic-setup.exe'
Invoke-WebRequest 'https://github.com/kreskon/Topify/releases/download/v1.0.1/topify_1.0.1_x64-setup.exe' -OutFile $classic
if ((Get-FileHash $classic).Hash -ne '55B915AEE76AE01B47BA6471FE14AF233D8095CCED1900F57E92900FA00605F9') { throw 'not the 1.0.1 setup' }
Check 'the classic setup ran' ((Run $classic @('/S')) -eq 0)
if (-not (Test-Path $old)) { throw "the classic app is not at $old" }
New-Item -ItemType Directory -Force -Path (Split-Path $profileFile), (Split-Path $pin) | Out-Null
Set-Content -Path $profileFile -Value 'mine'
if (-not (Test-Path $runKey)) { New-Item -Path $runKey | Out-Null }
Set-ItemProperty -Path $runKey -Name topify -Value "`"$old`" --autostart"
if (-not (Test-Path $desktop)) {
    $link = $shell.CreateShortcut($desktop); $link.TargetPath = $old; $link.Save()
}
Copy-Item $desktop $pin
Write-Host "the classic shortcut's app id: '$(AppId $desktop)'"

Check "the classic app opens topify:// links ($(LinkCommand))" ((LinkCommand) -eq "`"$old`" `"%1`"")
Check 'the native setup ran' ((Run (Resolve-Path $Setup).Path @('/S')) -eq 0)
Check 'the native app starts' ((Run $new @('--self-check')) -eq 0)
Check 'the setup left the classic app alone' (Test-Path $old)
Check 'the Start menu entry opens the new app' ((Target $menu) -eq $new)
Check "the new app opens topify:// links ($(LinkCommand))" ((LinkCommand) -eq "`"$new`" `"%1`"")

Check 'the takeover ran' ((Run $new @('--take-over')) -eq 0)
Check "the classic app's uninstall entry is gone" (-not (Test-Path $entry))
# Its uninstaller deletes the folder last thing, after the entry.
for ($i = 0; $i -lt 20 -and (Test-Path (Split-Path $old)); $i++) { Start-Sleep -Milliseconds 500 }
Check "the classic app's folder is gone" (-not (Test-Path (Split-Path $old)))
Check 'the profile is untouched' ((Get-Content $profileFile) -eq 'mine')
$login = (Get-ItemProperty -Path $runKey).topify
Check "launch at login starts the new app ($login)" ($login -like '*topify-native.exe* --autostart')
foreach ($link in $desktop, $pin) {
    $name = Split-Path $link -Leaf
    Check "$name opens the new app" ((Target $link) -eq $new)
    Check "$name has no app id of the classic app's" (-not (AppId $link))
}
Check 'the Start menu entry is still there' ((Target $menu) -eq $new)
Check 'it still opens topify:// links' ((LinkCommand) -eq "`"$new`" `"%1`"")
Check 'a second takeover has nothing to do' ((Run $new @('--take-over')) -eq 0)

# And as the classic app's updater does it: from 1.0.1 straight to this setup, with nothing to press.
& "$env:LOCALAPPDATA\Programs\Topify Native\uninstall.exe" /S
for ($i = 0; $i -lt 60 -and (Test-Path $new); $i++) { Start-Sleep -Milliseconds 500 }
Check 'the new app is uninstalled for the second round' (-not (Test-Path $new))
Check 'the classic setup ran again' ((Run $classic @('/S')) -eq 0)
Check 'the setup finished by itself' ((Run (Resolve-Path $Setup).Path @('/P', '/R', '/UPDATE')) -eq 0)
$app = $null
for ($i = 0; $i -lt 60 -and -not $app; $i++) {
    Start-Sleep -Milliseconds 500
    $app = Get-CimInstance Win32_Process -Filter "Name = 'topify-native.exe'" | Select-Object -First 1
}
Check "it started the new app ($(if ($app) { $app.CommandLine }))" ($app -and $app.CommandLine -like '*--from-classic*')
# No screen to draw on here may end the app early, so the takeover itself is run as above.
Get-Process topify-native -ErrorAction SilentlyContinue | Stop-Process -Force

if ($failed) { exit 1 }
