# Converts real files by dragging them onto the wheel, with the built-in converter. Needs an e2e
# build of whirl and whirl-convert.
#   1: two JSON files: dropped in the middle, the wheel turns to Edit by mouse wheel and Page keys, and
#      a click on Format makes two new files; Ctrl+Z in the wheel
#      removes only those, and Explorer's and the desktop's own Ctrl+Z do the same.
#   2: a stand-in converter with three pages: a drop on a choice waits for it.
#   3: with whirl-convert.exe gone the wheel says so and starts nothing.
. (Join-Path $PSScriptRoot 'drag-lib.ps1')
Add-Type -AssemblyName System.Drawing

$pictures = Join-Path $out 'convert'
New-Item -ItemType Directory -Force $pictures | Out-Null
# Not under TEMP, which is a short name here and Explorer says the long one.
$work = Join-Path $env:USERPROFILE "whirl-convert-$PID"
$release = (Resolve-Path 'target/release').Path
$converter = Join-Path $release 'whirl-convert.exe'
$saved = Join-Path $release 'whirl-convert.real'
. (Join-Path $PSScriptRoot 'convert-lib.ps1')
Set-Pick 'manual'

function New-Folder($name, $files) {
  $folder = Join-Path $work $name
  New-Item -ItemType Directory -Force $folder | Out-Null
  foreach ($file in $files) { Set-Content -LiteralPath (Join-Path $folder $file) "{`"name`":`"$file`",`"list`":[1,2]}" -NoNewline }
  $folder
}

# Drags $files to the wheel, turns to Edit and clicks Format. It works, so the wheel closes.
function Convert-Format($what, $files) {
  $script:source = Start-Source $files
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag $what $from (Read-Log $sourceLog).Length
  Move-Mouse 400 390
  Assert-Line $what $whirlLog $from 'menu pages=' 30000 | Out-Host
  Start-Sleep -Milliseconds 500
  Set-Button $false
  Assert-Line $what $whirlLog $from 'drag drop files=' | Out-Host
  Start-Sleep -Milliseconds 700
  & (Join-Path $PSScriptRoot 'mouse.ps1') -Turn -120
  Assert-Line $what $whirlLog $from 'set=tools ' 5000 | Out-Host
  Start-Sleep -Milliseconds 500
  Invoke-Click 'Format'
  Assert-Line $what $whirlLog $from 'convert done converted=\d failed=0' 60000 | Out-Host
  Assert-Line $what $whirlLog $from 'close reason=done' 20000 | Out-Host
  Stop-Process -Id $script:source.Id
  Start-Sleep -Seconds 1
}

# Opens the wheel by its shortcut, which gives it the keyboard, and sends it Ctrl+Z.
function Undo-InWheel($what, $said) {
  $from = (Read-Log $whirlLog).Length
  Send-Keys 'alt+q'
  Assert-Line $what $whirlLog $from 'open mode=hotkey' | Out-Host
  Start-Sleep -Seconds 1
  Send-Keys 'ctrl+z'
  Assert-Line $what $whirlLog $from 'undo done failed=0' 30000 | Out-Host
  Assert-Line $what $whirlLog $from "note=Some\(`"$said`"" | Out-Host
  Send-Keys 'esc'
  Assert-Line $what $whirlLog $from 'close reason=' 20000 | Out-Host
}

function Get-Hashes($folder) {
  (Get-ChildItem -LiteralPath $folder -Filter ?.json | Sort-Object Name | ForEach-Object { "$((Get-FileHash -LiteralPath $_.FullName).Hash) $($_.Name)" }) -join '; '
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
  Assert-Equal '1 formats' 'YAML,CSV,XML,TOML,JSONL,ZIP,7Z' (Get-Labels)
  Assert-Line '1' $whirlLog $from 'hub=\[2 files\|1 of 2\|Drop here for more\]'
  Save-Screen '1-drag.png'
  # The corners of the large window must show what was there before the wheel opened.
  Assert-Unchanged '1' '0-before.png' '1-drag.png' @((245, 345), (245, 0), (245, 15), (240, 345), (210, 0), (240, 180), (230, 225), (230, 315))
  # Let go in the middle: nothing is picked, and the wheel turns without a click first.
  Set-Button $false
  Assert-Line '1' $whirlLog $from 'drag drop files=2'
  Assert-Line '1' $whirlLog $from 'hub=\[2 files\|1 of 2\|Scroll for more\]'
  Start-Sleep -Milliseconds 700
  Save-Screen '1-dropped.png'
  Assert-Equal '1 nothing converted' 'a.json,b.json' (Get-Names $one)
  & (Join-Path $PSScriptRoot 'mouse.ps1') -Turn -120
  Assert-Line '1' $whirlLog $from 'set=tools ' 5000
  $mark = (Read-Log $whirlLog).Length
  Send-Keys 'pgup'
  Assert-Line '1' $whirlLog $mark 'set=convert ' 5000
  $mark = (Read-Log $whirlLog).Length
  Send-Keys 'pgdn'
  Assert-Line '1' $whirlLog $mark 'set=tools ' 5000
  Start-Sleep -Milliseconds 500
  Assert-Equal '1 tools' 'Format,Minify' (Get-Labels)
  Save-Screen '1-tools.png'
  Invoke-Click 'Format'
  Assert-Line '1' $whirlLog $from 'convert done converted=2 failed=0' 60000
  Start-Sleep -Milliseconds 700
  Save-Screen '2-finished.png'
  Assert-Equal '1 files after converting' 'a (2).json,a.json,b (2).json,b.json' (Get-Names $one)
  Assert-Equal '1 originals' $before (Get-Hashes $one)
  Assert-NoConverter '1'
  Assert-Line '1' $whirlLog $from 'close reason=done' 20000
  Stop-Process -Id $source.Id
  Start-Sleep -Seconds 1
  Undo-InWheel 'wheel' 'Undone'
  Assert-Equal '1 files after undo' 'a.json,b.json' (Get-Names $one)
  Assert-Equal '1 originals after undo' $before (Get-Hashes $one)
  # Whirl was first: Explorer's Ctrl+Z after it takes nothing and brings nothing back.
  Undo-InExplorer 'whirl-first' $one (Get-Tree $one) -gone

  # Explorer is first: Whirl then says the files are gone.
  $again = New-Folder 'run1b' 'a.json'
  $tree = Get-Tree $again
  Convert-Format 'explorer-first' @(Join-Path $again 'a.json')
  Assert-Equal 'explorer-first files' 'a (2).json,a.json' (Get-Names $again)
  Undo-InExplorer 'explorer-first' $again $tree
  Undo-InWheel 'explorer-first' 'Already undone'

  # The desktop.
  $desktop = [Environment]::GetFolderPath('Desktop')
  $on = Join-Path $desktop 'whirl-undo.json'
  Set-Content -LiteralPath $on '{"a":1}' -NoNewline
  $tree = Get-Tree $desktop
  Convert-Format 'desktop' @($on)
  Assert-Equal 'desktop new file' $true (Test-Path -LiteralPath (Join-Path $desktop 'whirl-undo (2).json'))
  (New-Object -ComObject Shell.Application).MinimizeAll()
  Start-Sleep -Seconds 2
  # An empty place of the desktop: its icons are on the left, and a runner can have a system
  # message in the middle.
  Move-Mouse 900 150
  Set-Button $true
  Set-Button $false
  Start-Sleep -Seconds 1
  Send-Undo 'desktop' $desktop $tree '^(Progman|WorkerW)$'
  Save-Screen 'desktop.png'
  [IO.File]::Delete($on)
  Stop-Process -Id $whirl.Id
  Start-Sleep -Seconds 2

  # 2
  Move-Item -LiteralPath $converter $saved -Force
  $menu = @{ pages = @(
      @{ title = 'Convert'; items = @(
          @{ id = 'png'; label = 'PNG'; icon = 'Image' },
          @{ id = 'jpg'; label = 'JPG'; icon = 'Image'; options = @(@{ id = 'small'; label = 'Small' }, @{ id = 'balanced'; label = 'Balanced' }, @{ id = 'best'; label = 'Best' }) },
          @{ id = 'pdf'; label = 'PDF'; icon = 'FileText'; choose = $true; options = @(@{ id = 'one'; label = 'One PDF'; join = $true }, @{ id = 'each'; label = 'Separate' }) },
          @{ id = 'webp'; label = 'WEBP'; icon = 'Image' }) },
      @{ title = 'Convert 2'; items = @(@{ id = 'bmp'; label = 'BMP'; icon = 'Image' }, @{ id = 'tiff'; label = 'TIFF'; icon = 'Image' }) },
      @{ title = 'Edit'; items = @(@{ id = 'half'; label = 'Half'; icon = 'Minimize2' }, @{ id = 'rotate'; label = 'Rotate'; icon = 'RefreshCw' }) }) }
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
