# Converts real files by dragging them onto the wheel, with the built-in converter. Needs an e2e
# build of whirl and whirl-convert.
#   1: two JSON files: the drag turns to Tools and drops on Format: two new files; Undo removes only those.
#   2: a stand-in converter with three pages: a drag rests on a page mark to turn, and a drop on
#      a choice waits for it.
#   3: with whirl-convert.exe gone the wheel says so and starts nothing.
. (Join-Path $PSScriptRoot 'drag-lib.ps1')
Add-Type -AssemblyName System.Drawing

$pictures = Join-Path $out 'convert'
New-Item -ItemType Directory -Force $pictures | Out-Null
$work = Join-Path $env:TEMP "whirl-convert-$PID"
$release = (Resolve-Path 'target/release').Path
$converter = Join-Path $release 'whirl-convert.exe'
$saved = Join-Path $release 'whirl-convert.real'

function New-Folder($name, $files) {
  $folder = Join-Path $work $name
  New-Item -ItemType Directory -Force $folder | Out-Null
  foreach ($file in $files) { Set-Content -LiteralPath (Join-Path $folder $file) "{`"name`":`"$file`",`"list`":[1,2]}" -NoNewline }
  $folder
}

function Get-Names($folder) {
  (Get-ChildItem -LiteralPath $folder -Force | Sort-Object Name | ForEach-Object Name) -join ','
}

function Get-Hashes($folder) {
  (Get-ChildItem -LiteralPath $folder -Filter ?.json | Sort-Object Name | ForEach-Object { "$((Get-FileHash -LiteralPath $_.FullName).Hash) $($_.Name)" }) -join '; '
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

# The names the last state line of an e2e build puts on the wheel, in order.
function Get-Labels {
  $line = (Read-Log $whirlLog) -split "`n" | Where-Object { $_ -match ' state session=' } | Select-Object -Last 1
  if ($line -match ' at=\[(.*)\]') { ($Matches[1] -split ';' | Where-Object { $_ } | ForEach-Object { ($_ -split '@')[0] }) -join ',' }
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
# Where the last state line of an e2e build puts a label matching $label.
function Find-Label($label) {
  $until = (Get-Date).AddSeconds(10)
  do {
    $line = (Read-Log $whirlLog) -split "`n" | Where-Object { $_ -match ' state session=' } | Select-Object -Last 1
    if ($line -match "[\[;]$label@(-?\d+),(-?\d+);") { return [int]$Matches[1], [int]$Matches[2] }
    Start-Sleep -Milliseconds 100
  } while ((Get-Date) -lt $until)
  $failures.Add("not on the wheel: $label")
  400, 380
}

function Assert-NoConverter($what) {
  Assert-Equal "$what converter processes" 0 @(Get-Process whirl-convert, whirl-media -ErrorAction SilentlyContinue).Count
}

$whirl = $null
$source = $null
try {
  # 1
  $whirl = Start-Whirl
  $one = New-Folder 'run1' 'a.json', 'b.json'
  $before = Get-Hashes $one
  Write-Host "1 before $before"
  $source = Start-Source (Join-Path $one 'a.json'), (Join-Path $one 'b.json')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag '1' $from (Read-Log $sourceLog).Length -before (Join-Path $pictures '0-before.png')
  Move-Mouse 400 390
  Assert-Line '1' $whirlLog $from 'menu pages=2 items=9' 30000
  Start-Sleep -Milliseconds 500
  Assert-Equal '1 formats' 'YAML,CSV,XML,TOML,JSONL,Page1,Page2' (Get-Labels)
  $at = Find-Label 'Page2'
  Move-Mouse $at[0] $at[1]
  Assert-Line '1' $whirlLog $from 'set=tools ' 5000
  Start-Sleep -Milliseconds 500
  Assert-Equal '1 tools' 'Format,Minify,ZIP,7Z,Page1,Page2' (Get-Labels)
  Save-Screen '1-tools.png'
  # The corners of the large window must show what was there before the wheel opened.
  Assert-Unchanged '1' '0-before.png' '1-tools.png' @((245, 345), (245, 0), (245, 15), (240, 345), (210, 0), (240, 180), (230, 225), (230, 315))
  $at = Find-Label 'Format'
  Move-Mouse $at[0] $at[1]
  Start-Sleep -Milliseconds 300
  Set-Button $false
  Assert-Line '1' $whirlLog $from 'drag drop files=2'
  Assert-Line '1' $whirlLog $from 'convert done converted=2 failed=0' 60000
  Start-Sleep -Milliseconds 700
  Save-Screen '2-finished.png'
  Assert-Equal '1 files after converting' 'a (2).json,a.json,b (2).json,b.json' (Get-Names $one)
  Assert-Equal '1 originals' $before (Get-Hashes $one)
  Assert-NoConverter '1'
  Invoke-Click 'Undo'
  Assert-Line '1' $whirlLog $from 'undo done failed=0' 30000
  Assert-Equal '1 files after undo' 'a.json,b.json' (Get-Names $one)
  Assert-Equal '1 originals after undo' $before (Get-Hashes $one)
  Assert-Line '1' $whirlLog $from 'close reason=' 20000
  Stop-Process -Id $source.Id
  Stop-Process -Id $whirl.Id
  Start-Sleep -Seconds 2

  # 2
  Move-Item -LiteralPath $converter $saved -Force
  $menu = @{ pages = @(
      @{ title = 'Formats'; items = @(
          @{ id = 'png'; label = 'PNG'; icon = 'Image' },
          @{ id = 'jpg'; label = 'JPG'; icon = 'Image'; options = @(@{ id = 'small'; label = 'Small' }, @{ id = 'balanced'; label = 'Balanced' }, @{ id = 'best'; label = 'Best' }) },
          @{ id = 'pdf'; label = 'PDF'; icon = 'FileText'; choose = $true; options = @(@{ id = 'one'; label = 'One PDF'; join = $true }, @{ id = 'each'; label = 'Separate' }) },
          @{ id = 'webp'; label = 'WEBP'; icon = 'Image' }) },
      @{ title = 'More formats'; items = @(@{ id = 'bmp'; label = 'BMP'; icon = 'Image' }, @{ id = 'tiff'; label = 'TIFF'; icon = 'Image' }) },
      @{ title = 'Tools'; items = @(@{ id = 'half'; label = 'Half'; icon = 'Minimize2' }, @{ id = 'rotate'; label = 'Rotate'; icon = 'RefreshCw' }) }) }
  Set-Content -LiteralPath (Join-Path $release 'menu.json') ($menu | ConvertTo-Json -Depth 8 -Compress) -Encoding Ascii
  Add-Type -OutputType ConsoleApplication -OutputAssembly $converter -TypeDefinition @'
public static class Program {
  public static int Main(string[] args) {
    if (args.Length == 0 || args[0] != "menu") return 1;
    var here = System.AppDomain.CurrentDomain.BaseDirectory;
    System.Console.Write(System.IO.File.ReadAllText(System.IO.Path.Combine(here, "menu.json")));
    return 0;
  }
}
'@
  $whirl = Start-Whirl
  $two = New-Folder 'run2' 'a.json', 'b.json'
  $before = Get-Hashes $two
  $source = Start-Source (Join-Path $two 'a.json'), (Join-Path $two 'b.json')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag '2' $from (Read-Log $sourceLog).Length
  Move-Mouse 400 390
  Assert-Line '2' $whirlLog $from 'menu pages=3 items=8' 30000
  Start-Sleep -Milliseconds 500
  Save-Screen '3-page-formats.png'
  foreach ($page in @(@(2, 'more', '4-page-more.png'), @(3, 'tools', '5-page-tools.png'), @(1, 'convert', '6-page-formats-again.png'))) {
    $at = Find-Label "Page$($page[0])"
    Move-Mouse $at[0] $at[1]
    Assert-Line '2' $whirlLog $from "set=$($page[1]) " 5000
    Start-Sleep -Milliseconds 300
    Save-Screen $page[2]
  }
  $at = Find-Label 'PDF'
  Move-Mouse $at[0] $at[1]
  Start-Sleep -Milliseconds 500
  Set-Button $false
  Assert-Line '2' $whirlLog $from 'drag drop files=2'
  Start-Sleep -Milliseconds 800
  Save-Screen '7-pdf-choice.png'
  Find-Label 'One PDF' | Out-Null
  Assert-Equal '2 files' 'a.json,b.json' (Get-Names $two)
  Assert-Equal '2 originals' $before (Get-Hashes $two)
  Assert-NoConverter '2'
  Stop-Process -Id $source.Id
  Stop-Process -Id $whirl.Id
  Start-Sleep -Seconds 2

  # 3
  Move-Item -LiteralPath $converter (Join-Path $work 'stand-in.exe') -Force
  $whirl = Start-Whirl
  $three = New-Folder 'run3' 'a.json'
  $before = Get-Hashes $three
  $source = Start-Source (Join-Path $three 'a.json')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag '3' $from (Read-Log $sourceLog).Length
  Move-Mouse 400 390
  Assert-Line '3' $whirlLog $from 'note=Some\("The converter is missing' 10000
  Start-Sleep -Milliseconds 500
  Save-Screen '8-missing.png'
  Set-Button $false
  Start-Sleep -Seconds 2
  Assert-Equal '3 files' 'a.json' (Get-Names $three)
  Assert-Equal '3 originals' $before (Get-Hashes $three)
  Assert-NoConverter '3'
} finally {
  Set-Button $false
  foreach ($process in $source, $whirl) {
    if ($process) { Stop-Process -Id $process.Id -ErrorAction SilentlyContinue }
  }
  if (Test-Path -LiteralPath $saved) { Move-Item -LiteralPath $saved $converter -Force }
  Write-Host '--- whirl.log'
  Write-Host (Read-Log $whirlLog)
  if (Test-Path -LiteralPath $whirlLog) { Copy-Item -LiteralPath $whirlLog (Join-Path $pictures 'whirl.log') -Force }
}

if ($failures.Count -gt 0) {
  Write-Host "FAILED: $($failures -join '; ')"
  exit 1
}
Write-Host 'PASS: 1, 2, 3'
