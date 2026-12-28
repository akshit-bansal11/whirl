# Simulated mouse input, log reading and assertions, shared by the drag tests. Dot-source it.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace W -Name U -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern bool MoveWindow(System.IntPtr hwnd, int x, int y, int w, int h, bool repaint);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr hwnd);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, System.UIntPtr extra);
'@

$out = Join-Path $PSScriptRoot 'out'
New-Item -ItemType Directory -Force $out | Out-Null
$whirlLog = Join-Path $env:APPDATA 'Whirl/logs/whirl.log'
$sourceLog = Join-Path $out 'source.log'
$failures = New-Object System.Collections.Generic.List[string]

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

function Send-Keys($keys) { & (Join-Path $PSScriptRoot 'tap.ps1') $keys }

# Presses at a source, carries what it holds to the middle of the screen and taps Alt+Q.
function Start-FileDrag($scenario, $whirlFrom, $sourceFrom, $x = 100, $y = 80, $startLine = 'drag start', $before = '') {
  Move-Mouse $x $y
  Set-Button $true
  Assert-Line $scenario $sourceLog $sourceFrom $startLine
  Move-Mouse 400 380
  if ($before) { & (Join-Path $PSScriptRoot 'screen.ps1') -Out $before }
  Send-Keys 'alt+q'
  Assert-Line $scenario $whirlLog $whirlFrom 'open mode=drag'
  Start-Sleep -Milliseconds 500
}
