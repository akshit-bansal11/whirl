# Drives a real file drag over the wheel with simulated input and checks both logs.
#   C: the shortcut with no button held opens a normal wheel (proves the harness).
#   A: the shortcut during a drag opens the wheel, which receives the drop.
#   B: a drag that leaves the wheel still lands in another window, and the wheel closes.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -Namespace W -Name U -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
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

# Presses on the source, carries the files to the middle of the screen and taps Alt+Q.
function Start-FileDrag($scenario, $whirlFrom, $sourceFrom) {
  Move-Mouse 100 80
  Set-Button $true
  Assert-Line $scenario $sourceLog $sourceFrom 'drag start'
  Move-Mouse 400 380
  Send-Keys 'alt+q'
  Assert-Line $scenario $whirlLog $whirlFrom 'open mode=drag'
  Start-Sleep -Milliseconds 500
}

$whirl = $null
$source = $null
try {
  $from = (Read-Log $whirlLog).Length
  $whirl = Start-Process (Resolve-Path 'target/release/whirl.exe') -PassThru
  if (-not (Wait-Line $whirlLog $from '\bready\b' 30000)) { throw 'whirl never logged ready' }
  $source = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-File', (Join-Path $PSScriptRoot 'drag-source.ps1')
  if (-not (Wait-Line $sourceLog 0 'shown' 30000)) { throw 'the drag source never showed' }
  Start-Sleep -Milliseconds 500

  # C
  Move-Mouse 600 500
  $from = (Read-Log $whirlLog).Length
  Send-Keys 'alt+q'
  Assert-Line 'C' $whirlLog $from 'open mode=hotkey'
  Start-Sleep -Milliseconds 500
  Send-Keys 'esc'
  Assert-Line 'C' $whirlLog $from 'close reason='
  Start-Sleep -Milliseconds 500

  # A
  $from = (Read-Log $whirlLog).Length
  $sourceFrom = (Read-Log $sourceLog).Length
  Start-FileDrag 'A' $from $sourceFrom
  Move-Mouse 500 380
  Start-Sleep -Milliseconds 300
  & (Join-Path $PSScriptRoot 'screen.ps1') -Out (Join-Path $out 'drag.png')
  Set-Button $false
  Assert-Line 'A' $whirlLog $from 'drag enter files=2'
  Assert-Line 'A' $whirlLog $from 'drag drop files=2'
  Assert-Line 'A' $sourceLog $sourceFrom '(?m)effect=Copy\r?$'
  foreach ($name in 'drag-a.txt', 'drag-b.txt') {
    if (-not (Test-Path -LiteralPath (Join-Path $out $name))) { $failures.Add("A lost $name") }
  }
  Start-Sleep -Seconds 2

  # B
  $from = (Read-Log $whirlLog).Length
  $sourceFrom = (Read-Log $sourceLog).Length
  Start-FileDrag 'B' $from $sourceFrom
  Move-Mouse 900 100
  Start-Sleep -Milliseconds 300
  Set-Button $false
  Assert-Line 'B' $sourceLog $sourceFrom 'other drop'
  Assert-Line 'B' $whirlLog $from 'close reason=drag' 2000
  if ((Read-Log $whirlLog).Substring($from) -match 'drag drop') {
    Write-Host 'B FAIL: the wheel got the drop'
    $failures.Add('B the wheel got the drop')
  }
} finally {
  Set-Button $false
  foreach ($process in $source, $whirl) {
    if ($process) { Stop-Process -Id $process.Id -ErrorAction SilentlyContinue }
  }
  Write-Host '--- whirl.log'
  Write-Host (Read-Log $whirlLog)
  Write-Host '--- source.log'
  Write-Host (Read-Log $sourceLog)
  if (Test-Path -LiteralPath $whirlLog) { Copy-Item -LiteralPath $whirlLog (Join-Path $out 'whirl.log') -Force }
}

if ($failures.Count -gt 0) {
  Write-Host "FAILED: $($failures -join '; ')"
  exit 1
}
Write-Host 'PASS: A, B, C'
