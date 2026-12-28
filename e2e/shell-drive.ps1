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
  Assert-Line 'shortcut' $whirlLog $from 'event Open'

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
  Assert-Line 'shortcut during a drag' $whirlLog $from 'event Open'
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

  # Quit while busy waits for the conversion; a stuck one is given 10 s at most.
  foreach ($mode in '--busy', '--stuck') {
    $from = (Read-Log $whirlLog).Length
    $shell = Start-Shell $mode
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [W.S]::PostMessageW((Get-ShellWindow), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    Assert-Exit "quit $mode" $shell 15000
    Write-Host "quit $mode took $($clock.ElapsedMilliseconds) ms"
    Assert-Line "quit $mode cancels" $whirlLog $from 'event cancel[\s\S]*finishing up'
    if ($mode -eq '--stuck') { Check 'a stuck quit waits about 10 s' ($clock.ElapsedMilliseconds -ge 9000) }
    else { Check 'a busy quit ends when the conversion does' ($clock.ElapsedMilliseconds -lt 8000) }
  }

  # Windows shutting down: WM_QUERYENDSESSION, then WM_ENDSESSION.
  $from = (Read-Log $whirlLog).Length
  $shell = Start-Shell '--busy'
  $window = Get-ShellWindow
  Check 'shutdown is allowed' ([W.S]::SendMessageW($window, 0x0011, [IntPtr]::Zero, [IntPtr]::Zero) -eq [IntPtr]1)
  [W.S]::PostMessageW($window, 0x0016, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  Assert-Exit 'shutdown' $shell 15000
  Assert-Line 'shutdown cancels' $whirlLog $from 'event cancel[\s\S]*session ends'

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
