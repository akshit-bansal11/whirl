# Installs the setup file, starts the program, turns on Start with Windows, upgrades over it and
# uninstalls while it runs. The program is the shell test program under its final name.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'footprint.ps1')
$Setup = (Resolve-Path $Setup).Path
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Whirl'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$link = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Whirl.lnk'
$data = Join-Path $env:APPDATA 'Whirl'
$log = Join-Path $data 'logs/whirl.log'

if ((Start-Process $Setup -ArgumentList '/S' -Wait -PassThru).ExitCode -ne 0) { throw 'the installer failed' }
$dir = (Get-ItemProperty $key).InstallLocation.Trim('"')
if (-not $dir.StartsWith($env:LOCALAPPDATA)) { throw "Not a per-user install: $dir" }
foreach ($name in 'whirl.exe', 'LICENSE', 'THIRD-PARTY-NOTICES.txt', 'uninstall.exe') {
  if (-not (Test-Path (Join-Path $dir $name))) { throw "$name is not in the install folder" }
}
if (-not (Test-Path $link)) { throw 'no Start menu entry' }
Show-Size 'install folder' $dir

$exe = Join-Path $dir 'whirl.exe'
$app = Start-Process $exe -PassThru
for ($i = 0; $i -lt 100 -and -not (Select-String -Path $log -Pattern '\bready\b' -Quiet -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 200 }
Start-Sleep -Seconds 20
if ($app.HasExited) { throw 'the installed program stopped' }
Show-Footprint 'installed program' $app.Id
if ((Start-Process $exe -ArgumentList '--autostart', 'on' -Wait -PassThru).ExitCode -ne 0) { throw 'autostart on failed' }
$config = Join-Path $data 'config.json'
Set-Content $config '{ "version": 1 }'
$before = (Get-FileHash $config).Hash

# A second install over the running program has to close it.
if ((Start-Process $Setup -ArgumentList '/S' -Wait -PassThru).ExitCode -ne 0) { throw 'the upgrade failed' }
if (-not $app.WaitForExit(5000)) { throw 'the upgrade did not close the program' }
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 2

# The uninstaller hands over to a copy of itself, so wait for the files to go.
Start-Process (Join-Path $dir 'uninstall.exe') -ArgumentList '/S' -Wait
for ($i = 0; $i -lt 150 -and ((Test-Path $exe) -or (Test-Path $key)); $i++) { Start-Sleep -Milliseconds 200 }
if (-not $app.WaitForExit(5000)) { throw 'uninstall did not close the program' }
if ((Test-Path $exe) -or (Test-Path $key) -or (Test-Path $link)) { throw 'uninstall left the program behind' }
if ((Get-ItemProperty $run).Whirl) { throw 'uninstall left the Run entry' }
if ((Get-FileHash $config).Hash -ne $before) { throw 'uninstall changed config.json' }
Write-Host 'installed, upgraded, uninstalled; config kept'
