# Converts real files by dragging them onto the wheel. Needs Filee and an e2e build.
#   1: two PNGs dropped on PDF, One PDF clicked: one PDF appears; Undo removes only that.
#   2: one PNG dropped on JPG: one JPG appears.
#   3: with Filee hidden the wheel offers Install, and a drop there starts no process.
. (Join-Path $PSScriptRoot 'drag-lib.ps1')
Add-Type -AssemblyName System.Drawing

$pictures = Join-Path $out 'convert'
New-Item -ItemType Directory -Force $pictures | Out-Null
$work = Join-Path $env:TEMP "whirl-convert-$PID"

# Noise does not compress, so converting it takes long enough to be seen.
function New-Png($path, $seed) {
  $bitmap = [System.Drawing.Bitmap]::new(2500, 2500, [System.Drawing.Imaging.PixelFormat]::Format32bppRgb)
  $area = [System.Drawing.Rectangle]::new(0, 0, 2500, 2500)
  $data = $bitmap.LockBits($area, 'WriteOnly', $bitmap.PixelFormat)
  $bytes = [byte[]]::new($data.Stride * $data.Height)
  [System.Random]::new($seed).NextBytes($bytes)
  [System.Runtime.InteropServices.Marshal]::Copy($bytes, 0, $data.Scan0, $bytes.Length)
  $bitmap.UnlockBits($data)
  $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bitmap.Dispose()
}

function New-Folder($name, $files) {
  $folder = Join-Path $work $name
  New-Item -ItemType Directory -Force $folder | Out-Null
  $seed = 0
  foreach ($file in $files) { $seed++; New-Png (Join-Path $folder $file) $seed }
  $folder
}

function Get-Names($folder) {
  (Get-ChildItem -LiteralPath $folder -Force | Sort-Object Name | ForEach-Object Name) -join ','
}

function Get-Hashes($folder) {
  (Get-ChildItem -LiteralPath $folder -Filter *.png | Sort-Object Name | ForEach-Object { "$((Get-FileHash -LiteralPath $_.FullName).Hash) $($_.Name)" }) -join '; '
}

function Assert-Equal($what, $expected, $actual) {
  if ($expected -eq $actual) {
    Write-Host "$what ok: $actual"
  } else {
    Write-Host "$what FAIL: expected '$expected', got '$actual'"
    $failures.Add($what)
  }
}

function Save-Screen($name) {
  & (Join-Path $PSScriptRoot 'screen.ps1') -Out (Join-Path $pictures $name)
}

# Points inside the large window circle but outside every drawn slot must show what was there
# before the wheel opened. Each is a radius and an angle (clockwise from up) around (400, 380).
function Assert-Unchanged($what, $before, $after, $points) {
  $a = [System.Drawing.Bitmap]::new((Join-Path $pictures $before))
  $b = [System.Drawing.Bitmap]::new((Join-Path $pictures $after))
  $changed = foreach ($point in $points) {
    $radius, $degrees = $point
    $x = [int](400 + $radius * [Math]::Sin($degrees * [Math]::PI / 180))
    $y = [int](380 - $radius * [Math]::Cos($degrees * [Math]::PI / 180))
    $p = $a.GetPixel($x, $y)
    $q = $b.GetPixel($x, $y)
    if ([Math]::Abs($p.R - $q.R) + [Math]::Abs($p.G - $q.G) + [Math]::Abs($p.B - $q.B) -gt 12) { "($x,$y) $($p.Name) -> $($q.Name)" }
  }
  $a.Dispose()
  $b.Dispose()
  Assert-Equal "$what pixels outside the slots" '' (@($changed) -join '; ')
}

# Clicks what the last state line of an e2e build puts at a label matching $label.
function Invoke-Click($label, $picture) {
  $until = (Get-Date).AddSeconds(10)
  do {
    $line = (Read-Log $whirlLog) -split "`n" | Where-Object { $_ -match ' state session=' } | Select-Object -Last 1
    if ($line -match "[\[;]$label@(-?\d+),(-?\d+);") { break }
    $line = $null
    Start-Sleep -Milliseconds 100
  } while ((Get-Date) -lt $until)
  if (-not $line) { $failures.Add("nothing to click: $label"); return }
  Write-Host "click $label at $($Matches[1]),$($Matches[2])"
  [W.U]::SetCursorPos([int]$Matches[1], [int]$Matches[2]) | Out-Null
  [W.U]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 100
  Set-Button $true
  Set-Button $false
  if ($picture) { & (Join-Path $PSScriptRoot 'screen.ps1') -Out $picture }
}

function Start-Whirl {
  $from = (Read-Log $whirlLog).Length
  $process = Start-Process (Resolve-Path 'target/release/whirl.exe') -PassThru
  if (-not (Wait-Line $whirlLog $from 'drop target installed windows=[1-9]' 30000)) { throw 'whirl installed no drop target' }
  $process
}

function Start-Source($paths) {
  $from = (Read-Log $sourceLog).Length
  $process = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-File', "`"$(Join-Path $PSScriptRoot 'drag-source.ps1')`"", '-Files', "`"$($paths -join ';')`""
  if (-not (Wait-Line $sourceLog $from 'shown' 30000)) { throw 'the drag source never showed' }
  Start-Sleep -Milliseconds 500
  $process
}

$whirl = $null
$source = $null
try {
  $whirl = Start-Whirl

  # 0: the everyday wheel with the Apps ring, which lies from -90 to 90 degrees.
  Move-Mouse 400 380
  Save-Screen '0-before.png'
  $from = (Read-Log $whirlLog).Length
  Send-Keys 'alt+q'
  Assert-Line '0' $whirlLog $from 'open mode=hotkey'
  Start-Sleep -Milliseconds 500
  Send-Keys 'right'
  Send-Keys 'up'
  Start-Sleep -Milliseconds 500
  Save-Screen '0-apps-ring.png'
  Assert-Unchanged '0' '0-before.png' '0-apps-ring.png' @((215, 135), (240, 135), (215, 180), (240, 180), (215, 225), (240, 225), (240, 250))
  Send-Keys 'esc'
  Send-Keys 'esc'
  Assert-Line '0' $whirlLog $from 'close reason=esc'

  # 1
  $one = New-Folder 'run1' 'a.png', 'b.png'
  $before = Get-Hashes $one
  Write-Host "1 before $before"
  $source = Start-Source (Join-Path $one 'a.png'), (Join-Path $one 'b.png')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag '1' $from (Read-Log $sourceLog).Length -before (Join-Path $pictures '1-before.png')
  Move-Mouse 400 390
  Assert-Line '1' $whirlLog $from 'menu items=8' 30000
  Start-Sleep -Milliseconds 500
  Save-Screen '1-mid-drag.png'
  # The third of eight sectors, to the right: PDF.
  Move-Mouse 518 380
  Start-Sleep -Milliseconds 500
  Set-Button $false
  Assert-Line '1' $whirlLog $from 'drag drop files=2'
  Start-Sleep -Milliseconds 800
  Save-Screen '2-pdf-ring.png'
  # The PDF ring lies from 54 to 126 degrees. The strip showed between radius 230 and 250 at the top.
  Assert-Unchanged '1' '1-before.png' '2-pdf-ring.png' @((245, 345), (245, 0), (245, 15), (240, 345), (210, 0), (240, 180), (230, 225), (230, 315))
  Invoke-Click 'One[^@;]*' (Join-Path $pictures '3-progress.png')
  Assert-Line '1' $whirlLog $from 'convert done converted=2 failed=0' 120000
  Start-Sleep -Milliseconds 700
  Save-Screen '4-finished.png'
  Assert-Equal '1 files after converting' 'a.png,a_merged.pdf,b.png' (Get-Names $one)
  Assert-Equal '1 originals' $before (Get-Hashes $one)
  Invoke-Click 'Undo'
  Assert-Line '1' $whirlLog $from 'undo done failed=0' 30000
  Assert-Equal '1 files after undo' 'a.png,b.png' (Get-Names $one)
  Assert-Equal '1 originals after undo' $before (Get-Hashes $one)
  Assert-Line '1' $whirlLog $from 'close reason=' 15000
  Stop-Process -Id $source.Id
  Start-Sleep -Seconds 1

  # 2
  $two = New-Folder 'run2' 'one.png'
  $before = Get-Hashes $two
  Write-Host "2 before $before"
  $source = Start-Source (Join-Path $two 'one.png')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag '2' $from (Read-Log $sourceLog).Length
  Assert-Line '2' $whirlLog $from 'menu items=' 30000
  # The first sector, at the top: JPG, whose default is Balanced.
  Move-Mouse 400 262
  Start-Sleep -Milliseconds 500
  Set-Button $false
  Assert-Line '2' $whirlLog $from 'drag drop files=1'
  Assert-Line '2' $whirlLog $from 'convert done converted=1 failed=0' 120000
  Start-Sleep -Milliseconds 700
  Save-Screen '5-jpg-finished.png'
  Assert-Equal '2 files after converting' 'one.jpg,one.png' (Get-Names $two)
  Assert-Equal '2 originals' $before (Get-Hashes $two)
  Assert-Line '2' $whirlLog $from 'close reason=' 20000
  Stop-Process -Id $source.Id

  # 3
  Stop-Process -Id $whirl.Id
  Start-Sleep -Seconds 2
  $env:WHIRL_FILEE_CLI = Join-Path $work 'no-filee-here.exe'
  $whirl = Start-Whirl
  $three = New-Folder 'run3' 'one.png'
  $before = Get-Hashes $three
  $source = Start-Source (Join-Path $three 'one.png')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag '3' $from (Read-Log $sourceLog).Length
  Move-Mouse 400 270
  Assert-Line '3' $whirlLog $from 'drag enter files=1'
  Start-Sleep -Milliseconds 500
  Save-Screen '6-install.png'
  $others = { @(Get-CimInstance Win32_Process -Filter "Name='winget.exe' OR Name='cmd.exe'").Count }
  $count = & $others
  Set-Button $false
  Assert-Line '3' $whirlLog $from 'drag drop files=1'
  Assert-Line '3' $whirlLog $from 'close reason='
  Start-Sleep -Seconds 3
  Assert-Equal '3 cmd and winget processes' $count (& $others)
  if ((Read-Log $whirlLog).Substring($from) -match 'run kind=install') { $failures.Add('3 a drop ran the install') }
  Assert-Equal '3 files' 'one.png' (Get-Names $three)
  Assert-Equal '3 originals' $before (Get-Hashes $three)
} finally {
  Set-Button $false
  foreach ($process in $source, $whirl) {
    if ($process) { Stop-Process -Id $process.Id -ErrorAction SilentlyContinue }
  }
  Write-Host '--- whirl.log'
  Write-Host (Read-Log $whirlLog)
  if (Test-Path -LiteralPath $whirlLog) { Copy-Item -LiteralPath $whirlLog (Join-Path $pictures 'whirl.log') -Force }
}

if ($failures.Count -gt 0) {
  Write-Host "FAILED: $($failures -join '; ')"
  exit 1
}
Write-Host 'PASS: 1, 2, 3'
