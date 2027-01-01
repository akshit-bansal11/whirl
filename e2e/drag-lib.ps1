# Simulated mouse input, log reading and assertions, shared by the drag tests. Dot-source it.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace W -Name U -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern bool MoveWindow(System.IntPtr hwnd, int x, int y, int w, int h, bool repaint);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr hwnd);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, System.UIntPtr extra);
[StructLayout(LayoutKind.Sequential)] public struct PT { public int x; public int y; }
[StructLayout(LayoutKind.Sequential)] public struct RC { public int l; public int t; public int r; public int b; }
[DllImport("user32.dll")] public static extern System.IntPtr WindowFromPoint(PT p);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(System.IntPtr hwnd, System.Text.StringBuilder name, int max);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowW(string cls, string name);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr hwnd);
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr hwnd, out RC r);
'@

# Most tests here drop by hand: the wheel then leaves the drag to the user, as it does when it
# cannot take it by itself.
$env:WHIRL_E2E_BY_HAND = '1'

$out = Join-Path $PSScriptRoot 'out'
New-Item -ItemType Directory -Force $out | Out-Null
$whirlLog = Join-Path $env:APPDATA 'Whirl/logs/whirl.log'
$sourceLog = Join-Path $out 'source.log'
$failures = New-Object System.Collections.Generic.List[string]

# What is under a point and where the wheel is: says why a drag never reached it.
function Show-Wheel($x, $y) {
  $p = New-Object W.U+PT; $p.x = $x; $p.y = $y
  $name = New-Object System.Text.StringBuilder 128
  [W.U]::GetClassNameW([W.U]::WindowFromPoint($p), $name, 128) | Out-Null
  $wheel = [W.U]::FindWindowW('WhirlWheel', [NullString]::Value)
  $r = New-Object W.U+RC; [W.U]::GetWindowRect($wheel, [ref]$r) | Out-Null
  Write-Host "under ${x},${y}: $name; wheel visible=$([W.U]::IsWindowVisible($wheel)) at $($r.l),$($r.t) to $($r.r),$($r.b)"
}

function Read-Log($path) {
  if (Test-Path -LiteralPath $path) { [string](Get-Content -LiteralPath $path -Raw) } else { '' }
}

function Wait-Line($path, $from, $pattern, $ms) {
  $until = (Get-Date).AddMilliseconds($ms)
  do {
    $text = Read-Log $path
    if ($text.Length -gt $from -and $text.Substring($from) -match $pattern) { return $true }
    Start-Sleep -Milliseconds 50
  } while ((Get-Date) -lt $until)
  $false
}

function Assert-Line($scenario, $path, $from, $pattern, $ms = 3000) {
  if (Wait-Line $path $from $pattern $ms) {
    Write-Host "$scenario ok: $pattern"
  } else {
    Write-Host "$scenario FAIL: $pattern"
    $failures.Add("$scenario missing '$pattern'")
  }
}

function Move-Mouse($x, $y) {
  $start = [System.Windows.Forms.Cursor]::Position
  foreach ($i in 1..10) {
    [W.U]::SetCursorPos([int]($start.X + ($x - $start.X) * $i / 10), [int]($start.Y + ($y - $start.Y) * $i / 10)) | Out-Null
    [W.U]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 20
  }
  Write-Host "cursor $([System.Windows.Forms.Cursor]::Position)"
}

function Set-Button([bool]$down) {
  $flag = if ($down) { 0x0002 } else { 0x0004 }
  [W.U]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero)
}

function Send-Keys($keys, $phase = 'both') { & (Join-Path $PSScriptRoot 'tap.ps1') $keys -Phase $phase }

# Writes how an item is picked into the config, before Whirl starts: Quick closes the wheel as
# soon as the shortcut is let go, so a script that taps it and goes on needs Manual.
function Set-Pick($pick) {
  $config = Join-Path $env:APPDATA 'Whirl/config.json'
  if (-not (Test-Path -LiteralPath $config)) {
    $from = (Read-Log $whirlLog).Length
    $first = Start-Process (Resolve-Path 'target/release/whirl.exe') -PassThru
    if (-not (Wait-Line $whirlLog $from '\bready\b' 30000)) { throw 'whirl never logged ready' }
    Stop-Process -Id $first.Id
    $first.WaitForExit()
  }
  $json = Get-Content -LiteralPath $config -Raw | ConvertFrom-Json
  $json | Add-Member -Force NoteProperty pick $pick
  [IO.File]::WriteAllText($config, (ConvertTo-Json $json -Depth 20))
}

# Presses at a source, carries what it holds to the middle of the screen and taps Alt+Q.
function Start-FileDrag($scenario, $whirlFrom, $sourceFrom, $x = 100, $y = 80, $startLine = 'drag start', $before = '', $phase = 'both') {
  Move-Mouse $x $y
  Set-Button $true
  Assert-Line $scenario $sourceLog $sourceFrom $startLine
  Move-Mouse 400 380
  if ($before) { & (Join-Path $PSScriptRoot 'screen.ps1') -Out $before }
  Send-Keys 'alt+q' $phase
  Assert-Line $scenario $whirlLog $whirlFrom 'open mode=drag'
  Start-Sleep -Milliseconds 500
}
