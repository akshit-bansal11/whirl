# Drives the shell test program: tray, shortcut (also during a file drag), second start, Explorer
# restart message, quit, Windows shutting down, Start with Windows, handles.
param([Parameter(Mandatory)][string]$Exe)
. (Join-Path $PSScriptRoot 'drag-lib.ps1')
$Exe = (Resolve-Path $Exe).Path
Add-Type -Namespace W -Name S -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowW(string cls, string title);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint RegisterWindowMessageW(string name);
[DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern System.IntPtr SendMessageW(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
[StructLayout(LayoutKind.Sequential)] public struct ICONID { public int size; public System.IntPtr hwnd; public uint id; public System.Guid guid; }
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
[DllImport("user32.dll")] public static extern bool RegisterHotKey(System.IntPtr hwnd, int id, uint mods, uint vk);
[DllImport("user32.dll")] public static extern bool UnregisterHotKey(System.IntPtr hwnd, int id);
[DllImport("shell32.dll")] public static extern int Shell_NotifyIconGetRect(ref ICONID id, out RECT rect);
'@

function Check($name, [bool]$ok) {
  if ($ok) { Write-Host "ok: $name" } else { Write-Host "FAIL: $name"; $failures.Add($name) }
}
function Start-Shell($arguments) {
  $from = (Read-Log $whirlLog).Length
  $start = @{ FilePath = $Exe; PassThru = $true }
  if ($arguments) { $start.ArgumentList = $arguments }
  $process = Start-Process @start
  $null = $process.Handle
  Check 'ready' (Wait-Line $whirlLog $from 'ready held=Some\("Alt\+KeyQ"\) spare=Ok\(true\) next=Must' 15000)
  $process
}
function Get-ShellWindow { [W.S]::FindWindowW('WhirlShell', [NullString]::Value) }
function Test-Icon {
  $id = New-Object W.S+ICONID
  $id.size = [System.Runtime.InteropServices.Marshal]::SizeOf($id)
  $id.hwnd = Get-ShellWindow
  $id.id = 1
  $rect = New-Object W.S+RECT
  [W.S]::Shell_NotifyIconGetRect([ref]$id, [ref]$rect) -eq 0
}
function Assert-Exit($name, $process, $ms) {
  Check "$name exits" ($process.WaitForExit($ms))
  if ($process.HasExited) { Check "$name exit code 0" ($process.ExitCode -eq 0) } else { Stop-Process -Id $process.Id -Force }
  Check "$name leaves no window" ((Get-ShellWindow) -eq [IntPtr]::Zero)
}

$shell = Start-Shell
$source = $null
try {
  Check 'tray icon exists' (Test-Icon)

  $from = (Read-Log $whirlLog).Length
  Send-Keys 'alt+q'
  Assert-Line 'shortcut' $whirlLog $from 'event Hotkey'

  # The shortcut while another program holds a file drag.
  $sourceFrom = (Read-Log $sourceLog).Length
  $source = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-File', (Join-Path $PSScriptRoot 'drag-source.ps1')
  Check 'drag source shown' (Wait-Line $sourceLog $sourceFrom 'shown' 30000)
  Start-Sleep -Milliseconds 500
  $from = (Read-Log $whirlLog).Length
  Move-Mouse 100 80
  Set-Button $true
  Assert-Line 'drag' $sourceLog $sourceFrom 'drag start'
  Move-Mouse 500 380
  Send-Keys 'alt+q'
  Assert-Line 'shortcut during a drag' $whirlLog $from 'event Hotkey'
  Send-Keys 'esc'
  Set-Button $false

  $from = (Read-Log $whirlLog).Length
  $second = Start-Process $Exe -PassThru
  $null = $second.Handle
  Check 'second start exits' ($second.WaitForExit(10000) -and $second.ExitCode -eq 0)
  Assert-Line 'second start opens the first' $whirlLog $from 'event Open'

  # NIN_SELECT from the icon, as a left click sends it.
  $from = (Read-Log $whirlLog).Length
  [W.S]::PostMessageW((Get-ShellWindow), 0x8001, [IntPtr]::Zero, [IntPtr]0x10400) | Out-Null
  Assert-Line 'left click opens' $whirlLog $from 'event Open'

  $from = (Read-Log $whirlLog).Length
  [W.S]::PostMessageW((Get-ShellWindow), [W.S]::RegisterWindowMessageW('TaskbarCreated'), [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Assert-Line 'taskbar created' $whirlLog $from 'tray restored'
  Check 'tray icon still exists' (Test-Icon)

  [W.S]::PostMessageW((Get-ShellWindow), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Assert-Exit 'quit' $shell 5000

  # Windows shutting down while busy: WM_QUERYENDSESSION, then WM_ENDSESSION. A conversion is
  # cancelled and waited for; a stuck one is given 10 s at most.
  foreach ($mode in '--busy', '--stuck') {
    $from = (Read-Log $whirlLog).Length
    $shell = Start-Shell $mode
    $window = Get-ShellWindow
    Check 'shutdown is allowed' ([W.S]::SendMessageW($window, 0x0011, [IntPtr]::Zero, [IntPtr]::Zero) -eq [IntPtr]1)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [W.S]::PostMessageW($window, 0x0016, [IntPtr]1, [IntPtr]::Zero) | Out-Null
    Assert-Exit "shutdown $mode" $shell 15000
    Write-Host "shutdown $mode took $($clock.ElapsedMilliseconds) ms"
    Assert-Line "shutdown $mode cancels" $whirlLog $from 'event Cancel[\s\S]*session ends'
    if ($mode -eq '--stuck') { Check 'a stuck shutdown waits about 10 s' ($clock.ElapsedMilliseconds -ge 9000) }
    else { Check 'a busy shutdown ends when the conversion does' ($clock.ElapsedMilliseconds -lt 8000) }
  }

  # Whether nobody holds a shortcut: taken for a moment and given back. 3 is Ctrl+Alt, 1 Alt.
  function Test-Free($mods, $vk) {
    $free = [W.S]::RegisterHotKey([IntPtr]::Zero, 9, $mods, $vk)
    if ($free) { [W.S]::UnregisterHotKey([IntPtr]::Zero, 9) | Out-Null }
    $free
  }
  function Stop-Shell($process) {
    [W.S]::PostMessageW((Get-ShellWindow), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    Assert-Exit 'quit' $process 5000
  }

  # One shortcut at a time, and the old one is held again when the new one is taken.
  Check 'take F23' ([W.S]::RegisterHotKey([IntPtr]::Zero, 1, 3, 0x86))
  $from = (Read-Log $whirlLog).Length
  $shell = Start-Shell '--swap'
  Assert-Line 'swap' $whirlLog $from 'swap next=Ok\(true\) taken=Err\(Taken\) held=Some\("Ctrl\+Alt\+F24"\)'
  Check 'the replaced shortcut is free' (Test-Free 1 0x51)
  Check 'the new shortcut is held' (-not (Test-Free 3 0x87))
  Stop-Shell $shell
  [W.S]::UnregisterHotKey([IntPtr]::Zero, 1) | Out-Null

  # A request that times out leaves nothing registered, even when it is read later.
  $from = (Read-Log $whirlLog).Length
  $shell = Start-Shell '--late'
  Assert-Line 'late' $whirlLog $from 'late=Ok\(Err\(Late\)\)' 10000
  Start-Sleep -Seconds 1
  Check 'no shortcut after a late request' (Test-Free 3 0x87)
  Check 'the first shortcut is still held' (-not (Test-Free 1 0x51))
  Stop-Shell $shell

  # Another program owns Alt+Q: the shell starts and says so.
  Check 'take Alt+Q' ([W.S]::RegisterHotKey([IntPtr]::Zero, 2, 1, 0x51))
  $from = (Read-Log $whirlLog).Length
  $shell = Start-Process $Exe -PassThru
  $null = $shell.Handle
  Assert-Line 'taken at start' $whirlLog $from 'hotkey unavailable[\s\S]*ready held=None' 15000
  Stop-Shell $shell
  [W.S]::UnregisterHotKey([IntPtr]::Zero, 2) | Out-Null

  # A start while the old one is quitting waits for it to go, then takes over.
  $shell = Start-Shell '--slow-quit'
  [W.S]::PostMessageW((Get-ShellWindow), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Milliseconds 300
  $next = Start-Shell
  # The new one has a window by now, so only the old process is checked.
  Check 'the old one exits' ($shell.WaitForExit(5000))
  Stop-Shell $next

  $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  function Invoke-Shell($arguments) { (Start-Process $Exe -ArgumentList $arguments -Wait -PassThru).ExitCode }
  Check 'autostart on' ((Invoke-Shell '--autostart', 'on') -eq 0)
  Check 'autostart path is quoted' ((Get-ItemProperty $run).Whirl -eq "`"$Exe`"")
  Check 'autostart reads on' ((Invoke-Shell '--autostart', 'status') -eq 0)
  Check 'autostart off' ((Invoke-Shell '--autostart', 'off') -eq 0)
  Check 'autostart reads off' ((Invoke-Shell '--autostart', 'status') -eq 1)

  Check 'no handles left after 30 starts and quits' ((Invoke-Shell '--cycle') -eq 0)
} finally {
  foreach ($process in $shell, $source) {
    if ($process -and -not $process.HasExited) { Stop-Process -Id $process.Id -Force }
  }
  if (Test-Path -LiteralPath $whirlLog) {
    Copy-Item -LiteralPath $whirlLog (Join-Path $out 'whirl.log') -Force
    Get-Content -LiteralPath $whirlLog
  }
}
if ($failures.Count) { throw "failed: $($failures -join '; ')" }
