# Installs the real setup file, measures the installed Whirl, then upgrades over it and uninstalls
# while it runs. Numbers go to the log; WebView2 under Whirl, or a broken install, fails.
# -NoBuild writes the Run value itself, for a machine that only runs the finished programs.
param([Parameter(Mandatory)][string]$Setup, [switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$Setup = (Resolve-Path $Setup).Path
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Whirl'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$link = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Whirl.lnk'
$data = Join-Path $env:APPDATA 'Whirl'
$log = Join-Path $data 'logs/whirl.log'
$tap = Join-Path $PSScriptRoot 'tap.ps1'
Add-Type -Namespace W -Name G -MemberDefinition @'
[DllImport("user32.dll")] public static extern uint GetGuiResources(System.IntPtr process, uint flags);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowW(string cls, string title);
[DllImport("user32.dll")] public static extern System.IntPtr SendMessageW(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
'@

function Start-Installer($more) {
  if ((Start-Process $Setup -ArgumentList (@('/S') + $more | Where-Object { $_ }) -Wait -PassThru).ExitCode -ne 0) { throw 'the installer failed' }
}
function Find-Window($class) { [W.G]::FindWindowW($class, [NullString]::Value) }
function Send-Window($hwnd, $msg, $w, $l) { [W.G]::PostMessageW($hwnd, $msg, [IntPtr]$w, [IntPtr]$l) | Out-Null }
function Send-Tap($keys) { powershell -NoProfile -ExecutionPolicy Bypass -File $tap $keys }
function Read-NewLines($from) { Get-Content $log | Select-Object -Skip $from }
function Wait-New($from, $pattern) {
  for ($i = 0; $i -lt 150; $i++) {
    if ((Test-Path $log) -and (Read-NewLines $from | Select-String -Pattern $pattern -Quiet)) { return }
    Start-Sleep -Milliseconds 100
  }
  throw "the log never said $pattern"
}
function Get-Count { if (Test-Path $log) { @(Get-Content $log).Count } else { 0 } }

function Show-Footprint($when, $app, [switch]$Objects) {
  $all = @(Get-CimInstance Win32_Process)
  $tree = @($all | Where-Object ProcessId -eq $app.Id)
  for ($n = 0; $n -lt $tree.Count; $n++) {
    $parent = $tree[$n]
    $tree += @($all | Where-Object { $_.ParentProcessId -eq $parent.ProcessId -and $_.CreationDate -ge $parent.CreationDate })
  }
  if ($tree | Where-Object Name -eq 'msedgewebview2.exe') { throw 'msedgewebview2.exe runs under Whirl' }
  $perf = @{}
  Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_ }
  $private = 0; $total = 0
  foreach ($p in $tree) {
    $private += $perf[[int]$p.ProcessId].WorkingSetPrivate
    $total += $perf[[int]$p.ProcessId].WorkingSet
  }
  Write-Host ('MEASURE {0}: private {1:N1} MB, total {2:N1} MB, processes {3}' -f $when, ($private / 1MB), ($total / 1MB), $tree.Count)
  if ($Objects) {
    $process = Get-Process -Id $app.Id
    Write-Host "MEASURE ${when}: GDI $([W.G]::GetGuiResources($process.Handle, 0)), USER $([W.G]::GetGuiResources($process.Handle, 1)), threads $($process.Threads.Count)"
  }
}

# The installer has one place; a folder named on its command line is ignored.
$elsewhere = Join-Path $env:TEMP 'whirl-elsewhere'
Start-Installer "/D=$elsewhere"
if (Test-Path $elsewhere) { throw 'the installer followed /D=' }
$dir = (Get-ItemProperty $key).InstallLocation.Trim('"')
if (-not $dir.StartsWith($env:LOCALAPPDATA)) { throw "Not a per-user install: $dir" }
$programs = 'whirl.exe', 'whirl-convert.exe', 'whirl-media.exe'
foreach ($name in $programs + 'LICENSE', 'THIRD-PARTY-NOTICES.txt', 'uninstall.exe') {
  if (-not (Test-Path (Join-Path $dir $name))) { throw "$name is not in the install folder" }
}
if ((Get-FileHash (Join-Path $dir 'THIRD-PARTY-NOTICES.txt')).Hash -ne (Get-FileHash THIRD-PARTY-NOTICES.txt).Hash) {
  throw 'The installed notices are not the generated file'
}
if (-not (Test-Path $link)) { throw 'no Start menu entry' }
$exe = Join-Path $dir 'whirl.exe'
$size = (Get-ChildItem -LiteralPath $dir -Recurse -File | Measure-Object Length -Sum).Sum
Write-Host "MEASURE sizes (bytes): exe $((Get-Item $exe).Length), installer $((Get-Item $Setup).Length), installed $size"
if ((Get-Item $Setup).Length -gt 12MB) { throw 'the installer is over 12 MB' }
Get-ChildItem -LiteralPath $dir -Recurse -File | Sort-Object Name | ForEach-Object { Write-Host "MEASURE file $($_.Name): $($_.Length) bytes, sha256 $((Get-FileHash -LiteralPath $_.FullName).Hash.ToLower())" }

$from = Get-Count
$app = Start-Process $exe -PassThru
Wait-New $from '\bready\b'
Start-Sleep -Seconds 20
Show-Footprint '(a) 20 s after start' $app -Objects
if (Get-Process whirl-convert, whirl-media -ErrorAction SilentlyContinue) { throw 'a converter process runs while Whirl is idle' }
foreach ($i in 1..20) {
  # A tap opens and closes: letting go of the shortcut on nothing closes the wheel.
  Send-Tap 'alt+q'; Start-Sleep -Milliseconds 1400
  # Counts that are the same here and after 20 are set up once, not leaked.
  if ($i -eq 1 -or $i -eq 10) { Show-Footprint "after open and close $i" $app -Objects }
}
Start-Sleep -Seconds 5
Show-Footprint '(b) after 20 opens and closes' $app -Objects
$ms = @(Read-NewLines $from | Select-String -Pattern 'painted session=\d+ ms=([\d.]+)' | ForEach-Object { [double]$_.Matches[0].Groups[1].Value })
if ($ms.Count -lt 20) { throw "only $($ms.Count) of 20 opens were painted" }
$sorted = @($ms | Sort-Object)
$p95 = $sorted[[int][Math]::Ceiling($sorted.Count * 0.95) - 1]
Write-Host "MEASURE opens: $($ms.Count), median $($sorted[[int][Math]::Floor($sorted.Count / 2)]) ms, p95 $p95 ms"

# Settings from the tray menu, as a person opens it: the icon's menu message, then the keys.
$shell = Find-Window 'WhirlShell'
Send-Window $shell 0x8001 0 0x007B
Start-Sleep -Seconds 1
foreach ($k in 0x28, 0x28, 0x0D) { Send-Window $shell 0x0100 $k 0; Start-Sleep -Milliseconds 200 }
Wait-New $from 'settings open'
Start-Sleep -Seconds 5
Show-Footprint '(c) settings open' $app
# WM_GETICON answers only an icon the window was given itself, here the one of whirl.exe: small and big.
foreach ($which in 0, 1) {
  if ([W.G]::SendMessageW((Find-Window 'WhirlSettings'), 0x7F, [IntPtr]$which, [IntPtr]::Zero) -eq [IntPtr]::Zero) { throw 'the settings window has no icon of its own' }
}
Send-Window (Find-Window 'WhirlSettings') 0x0010 0 0
Start-Sleep -Seconds 10
if ((Find-Window 'WhirlSettings') -ne [IntPtr]::Zero) { throw 'settings did not close' }
Show-Footprint '(d) 10 s after closing settings' $app -Objects

# A first open on a fresh start.
Send-Window $shell 0x0010 0 0
if (-not $app.WaitForExit(15000)) { throw 'Whirl did not quit when asked' }
$from = Get-Count
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 5
Send-Tap 'alt+q'
Wait-New $from 'painted session='
$first = (Read-NewLines $from | Select-String -Pattern 'painted session=\d+ ms=([\d.]+)' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "MEASURE first open: $first ms"
Read-NewLines $from | Select-String -Pattern 'warmed ms=|context kind=' | ForEach-Object { Write-Host "MEASURE first open: $($_.Line)" }
Send-Tap 'esc'

# "Start with Windows", written by the app's own function. The path must be in quotes.
if ($NoBuild) {
  Set-ItemProperty $run -Name Whirl -Value "`"$exe`""
} else {
  $env:WHIRL_INSTALLED_EXE = $exe
  cargo test --locked -p whirl --lib -- --ignored --exact autostart::tests::register_installed
  if ($LASTEXITCODE -ne 0) { throw 'the Run entry was not written' }
}
if ((Get-ItemProperty $run).Whirl -ne "`"$exe`"") { throw 'The Run value is not the quoted path' }
$config = Join-Path $data 'config.json'
if (-not (Test-Path $config)) { Set-Content $config '{ "version": 1 }' }
$before = (Get-FileHash $config).Hash

# Stand-ins for downloaded add-ons, under the names the downloader gives them.
$addons = Join-Path $dir 'addons'
New-Item -ItemType Directory -Force $addons | Out-Null
$downloaded = 'yt-dlp.exe', 'tools.addon.json', 'model.bin.whirl-part'
foreach ($name in $downloaded) { Set-Content (Join-Path $addons $name) 'stand-in' }

# A second install over the running program has to close it.
Start-Installer
if (-not $app.WaitForExit(5000)) { throw 'the upgrade did not close Whirl' }
foreach ($name in $downloaded) {
  if (-not (Test-Path (Join-Path $addons $name))) { throw "the upgrade removed the add-on file $name" }
}
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 3

# A file the installer did not write outlives the uninstaller, and so does its folder.
$mine = Join-Path $dir 'mine.txt'
Set-Content $mine 'kept'

$myAddon = Join-Path $addons 'mine.txt'
Set-Content $myAddon 'kept'

# The uninstaller hands over to a copy of itself, so wait for the files to go.
Start-Process (Join-Path $dir 'uninstall.exe') -ArgumentList '/S' -Wait
for ($i = 0; $i -lt 150 -and ((Test-Path $exe) -or (Test-Path $key)); $i++) { Start-Sleep -Milliseconds 200 }
if (-not $app.WaitForExit(5000)) { throw 'uninstall did not close Whirl' }
if ((Test-Path $exe) -or (Test-Path $key) -or (Test-Path $link)) { throw 'Uninstall left the program behind' }
foreach ($name in $programs) { if (Test-Path (Join-Path $dir $name)) { throw "Uninstall left $name" } }
if ((Get-ItemProperty $run).Whirl) { throw 'Uninstall left the Run entry' }
if ((Get-FileHash $config).Hash -ne $before) { throw 'Uninstall changed config.json' }
if (-not (Test-Path $mine)) { throw 'Uninstall removed a file it did not write' }
foreach ($name in $downloaded) {
  if (Test-Path (Join-Path $addons $name)) { throw "Uninstall left the add-on file $name" }
}
if (-not (Test-Path $myAddon)) { throw 'Uninstall removed a file in the add-ons folder that it did not put there' }
# An add-ons folder that only points elsewhere: nothing is removed through it.
Start-Installer
$elsewhere = Join-Path $env:TEMP 'whirl-addons-elsewhere'
New-Item -ItemType Directory -Force $elsewhere | Out-Null
foreach ($name in $downloaded) { Set-Content (Join-Path $elsewhere $name) 'stand-in' }
Rename-Item $addons 'addons-kept'
New-Item -ItemType Junction -Path $addons -Target $elsewhere | Out-Null
Start-Process (Join-Path $dir 'uninstall.exe') -ArgumentList '/S' -Wait
for ($i = 0; $i -lt 150 -and ((Test-Path $exe) -or (Test-Path $key)); $i++) { Start-Sleep -Milliseconds 200 }
if ((Test-Path $exe) -or (Test-Path $key)) { throw 'the second uninstall left the program behind' }
foreach ($name in $downloaded) {
  if (-not (Test-Path (Join-Path $elsewhere $name))) { throw "Uninstall removed $name through a junction" }
}
Write-Host 'installed, upgraded, uninstalled; config kept'
