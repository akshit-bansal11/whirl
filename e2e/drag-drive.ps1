# Drives a real file drag over the wheel with simulated input and checks both logs.
#   C: the shortcut with no button held opens a normal wheel (proves the harness).
#   A: the shortcut during a drag opens the wheel, which receives the drop.
#   B: a drag that leaves the wheel still lands in another window, and the wheel closes.
#   G: Escape closes the wheel while the button is held, over it and beside it.
#   D: a source that allows only a move gets no effect.
#   E: a real File Explorer drag; the originals stay as they were.
#   F: after a failed conversion left its note up, a new drag and the shortcut convert.
# A to G run in Manual mode. In Quick mode:
#   H: the shortcut let go before the drop, the wheel stays and takes the drop.
#   I: let go after the drop, the conversion goes on.
#   J: dropped in the middle and let go, the wheel scrolls and picks.
# From K on the wheel takes the drag by itself, over a window that would record a wrong drop.
#   K: Quick: held and repeating, then let go on a format.
#   L: Quick: let go in the middle, the wheel stays and takes a click.
#   M: Manual: the late release of the button picks nothing; a click does.
#   N: a link.
#   O: from File Explorer; the originals stay where they were.
. (Join-Path $PSScriptRoot 'drag-lib.ps1')
$pictures = Join-Path $PSScriptRoot 'out'
. (Join-Path $PSScriptRoot 'convert-lib.ps1')

# Opens nothing itself: waits for the Explorer window on $title, puts it at a known place and
# returns the item whose name matches.
function Find-ExplorerItem($title, $name) {
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $class = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, 'CabinetWClass')
  $isItem = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::ListItem)
  $until = (Get-Date).AddSeconds(30)
  do {
    Start-Sleep -Milliseconds 500
    $window = $root.FindAll('Children', $class) | Where-Object { $_.Current.Name -like "*$title*" } | Select-Object -First 1
    if ($window) {
      [W.U]::MoveWindow([IntPtr]$window.Current.NativeWindowHandle, 220, 100, 700, 560, $true) | Out-Null
      [W.U]::SetForegroundWindow([IntPtr]$window.Current.NativeWindowHandle) | Out-Null
      Start-Sleep -Seconds 1
      $items = @($window.FindAll('Descendants', $isItem))
      $found = $items | Where-Object { $_.Current.Name -like $name } | Select-Object -First 1
      if ($found) { return $found }
      Write-Host "Explorer items: $(($items | ForEach-Object { $_.Current.Name }) -join ', ')"
    }
  } while ((Get-Date) -lt $until)
  $null
}

Set-Pick 'manual'
$whirl = $null
$source = $null
try {
  $from = (Read-Log $whirlLog).Length
  $whirl = Start-Process (Resolve-Path 'target/release/whirl.exe') -PassThru
  if (-not (Wait-Line $whirlLog $from '\bready\b' 30000)) { throw 'whirl never logged ready' }
  if (-not (Wait-Line $whirlLog $from 'drop target installed windows=[1-9]' 10000)) { throw 'whirl installed no drop target' }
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
  Show-Wheel 500 380
  & (Join-Path $PSScriptRoot 'screen.ps1') -Out (Join-Path $out 'drag.png')
  # Dropped on the hub, not a slot: the wheel takes the files, starts nothing and, having more
  # pages, stays until Escape.
  Move-Mouse 400 390
  Start-Sleep -Milliseconds 300
  Set-Button $false
  Assert-Line 'A' $whirlLog $from 'drag enter files=2'
  Assert-Line 'A' $whirlLog $from 'drag drop files=2'
  Assert-Line 'A' $sourceLog $sourceFrom '(?m)effect=Copy\r?$'
  Start-Sleep -Milliseconds 700
  Send-Keys 'esc'
  Assert-Line 'A' $whirlLog $from 'close reason=esc'
  if ((Read-Log $whirlLog).Substring($from) -match 'run kind=') {
    Write-Host 'A FAIL: a drop on the hub started a run'
    $failures.Add('A a drop on the hub started a run')
  }
  foreach ($name in 'drag-a.json', 'drag-b.json') {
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

  # G
  foreach ($case in @(@('G over', 500, 380), @('G beside', 900, 500))) {
    Start-Sleep -Seconds 2
    $from = (Read-Log $whirlLog).Length
    $sourceFrom = (Read-Log $sourceLog).Length
    Start-FileDrag $case[0] $from $sourceFrom
    Move-Mouse $case[1] $case[2]
    Start-Sleep -Milliseconds 300
    Send-Keys 'esc'
    Assert-Line $case[0] $whirlLog $from 'close reason=esc' 2000
    # The source cancelled its own drag: the key was not swallowed.
    Assert-Line $case[0] $sourceLog $sourceFrom '(?m)^effect=None\r?$'
    Set-Button $false
  }

  # D
  Start-Sleep -Seconds 2
  $from = (Read-Log $whirlLog).Length
  $sourceFrom = (Read-Log $sourceLog).Length
  Start-FileDrag 'D' $from $sourceFrom 100 260 'move start'
  Move-Mouse 500 380
  Start-Sleep -Milliseconds 300
  Set-Button $false
  Assert-Line 'D' $sourceLog $sourceFrom '(?m)move effect=None\r?$'
  Assert-Line 'D' $whirlLog $from 'drag refused'
  Assert-Line 'D' $whirlLog $from 'close reason=drag' 2000
  if ((Read-Log $whirlLog).Substring($from) -match 'drag drop') {
    Write-Host 'D FAIL: the wheel took the drop'
    $failures.Add('D the wheel took the drop')
  }
  foreach ($name in 'drag-a.json', 'drag-b.json') {
    if (-not (Test-Path -LiteralPath (Join-Path $out $name))) { $failures.Add("D lost $name") }
  }

  # E
  Start-Sleep -Seconds 2
  $folder = Join-Path $env:TEMP 'whirl-explorer-drag'
  New-Item -ItemType Directory -Force $folder | Out-Null
  $files = 'e1.json', 'e2.json' | ForEach-Object { Join-Path $folder $_ }
  $files | ForEach-Object { Set-Content -LiteralPath $_ "content of $_" }
  $hashes = $files | ForEach-Object { (Get-FileHash -LiteralPath $_).Hash }
  Start-Process explorer.exe $folder
  $item = Find-ExplorerItem 'whirl-explorer-drag' 'e1*'
  if (-not $item) {
    Write-Host 'E FAIL: no Explorer item'
    $failures.Add('E no Explorer item')
  } else {
    $rect = $item.Current.BoundingRectangle
    $x = [int]($rect.X + [Math]::Min(20, $rect.Width / 2))
    $y = [int]($rect.Y + $rect.Height / 2)
    Write-Host "E item '$($item.Current.Name)' at $x,$y"
    $from = (Read-Log $whirlLog).Length
    Move-Mouse $x $y
    Set-Button $true
    Start-Sleep -Milliseconds 200
    Move-Mouse 500 420
    Send-Keys 'alt+q'
    Assert-Line 'E' $whirlLog $from 'open mode=drag'
    Start-Sleep -Milliseconds 500
    Move-Mouse 600 420
    Start-Sleep -Milliseconds 300
    & (Join-Path $PSScriptRoot 'screen.ps1') -Out (Join-Path $out 'explorer.png')
    Set-Button $false
    Assert-Line 'E' $whirlLog $from 'drag enter files=1'
    Assert-Line 'E' $whirlLog $from 'drag drop files=1'
    Start-Sleep -Seconds 2
    foreach ($i in 0, 1) {
      if ((Test-Path -LiteralPath $files[$i]) -and (Get-FileHash -LiteralPath $files[$i]).Hash -eq $hashes[$i]) {
        Write-Host "E ok: $(Split-Path $files[$i] -Leaf) unchanged"
      } else {
        $failures.Add("E changed or lost $(Split-Path $files[$i] -Leaf)")
      }
    }
  }

  # F
  Start-Sleep -Seconds 2
  Stop-Process -Id $source.Id
  $folder = Join-Path $env:TEMP "whirl-again-$PID"
  New-Item -ItemType Directory -Force $folder | Out-Null
  Set-Content -LiteralPath (Join-Path $folder 'broken.json') '{' -NoNewline
  Set-Content -LiteralPath (Join-Path $folder 'good.json') '{"a":1}' -NoNewline
  # The second drag starts while the note of the first is still up.
  foreach ($case in @(@('broken.json', 'converted=0 failed=1'), @('good.json', 'converted=1 failed=0'))) {
    $source = Start-Source (Join-Path $folder $case[0])
    $from = (Read-Log $whirlLog).Length
    Start-FileDrag 'F' $from (Read-Log $sourceLog).Length
    Move-Mouse 400 390
    Assert-Line 'F' $whirlLog $from 'menu pages=' 30000
    Start-Sleep -Milliseconds 500
    $at = Find-Label 'YAML'
    Move-Mouse $at[0] $at[1]
    Start-Sleep -Milliseconds 400
    Set-Button $false
    Assert-Line 'F' $whirlLog $from "convert done $($case[1])" 30000
    Start-Sleep -Milliseconds 500
    Stop-Process -Id $source.Id
  }
  Assert-Equal 'F files' 'broken.json,good.json,good.yaml' (Get-Names $folder)

  # Quick mode, the default: the shortcut is held while the file is carried.
  Stop-Process -Id $whirl.Id
  $whirl.WaitForExit()
  Set-Pick 'quick'
  $from = (Read-Log $whirlLog).Length
  $whirl = Start-Process (Resolve-Path 'target/release/whirl.exe') -PassThru
  if (-not (Wait-Line $whirlLog $from '\bready\b' 30000)) { throw 'whirl never logged ready' }
  if (-not (Wait-Line $whirlLog $from 'drop target installed windows=[1-9]' 10000)) { throw 'whirl installed no drop target' }
  Set-Content -LiteralPath (Join-Path $folder 'held.json') '{"a":1}' -NoNewline

  # H: let go before the drop: the wheel stays, and the file lands on it, not behind it.
  Start-Sleep -Seconds 2
  $source = Start-Source (Join-Path $folder 'held.json')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag 'H' $from (Read-Log $sourceLog).Length -phase 'down'
  Move-Mouse 400 390
  Assert-Line 'H' $whirlLog $from 'menu pages=' 30000
  Start-Sleep -Milliseconds 500
  Send-Keys 'alt+q' 'up'
  Start-Sleep -Milliseconds 700
  if ((Read-Log $whirlLog).Substring($from) -match 'close reason=') { $failures.Add('H letting go during the drag closed the wheel') }
  $at = Find-Label 'YAML'
  Move-Mouse $at[0] $at[1]
  Start-Sleep -Milliseconds 400
  Set-Button $false
  Assert-Line 'H' $whirlLog $from 'drag drop files=1'
  Assert-Line 'H' $whirlLog $from 'convert done converted=1 failed=0' 30000
  Stop-Process -Id $source.Id

  # I: drop, then let go. The conversion goes on in its wheel.
  Start-Sleep -Seconds 2
  $source = Start-Source (Join-Path $folder 'held.json')
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag 'I' $from (Read-Log $sourceLog).Length -phase 'down'
  Move-Mouse 400 390
  Assert-Line 'I' $whirlLog $from 'menu pages=' 30000
  Start-Sleep -Milliseconds 500
  $at = Find-Label 'YAML'
  Move-Mouse $at[0] $at[1]
  Start-Sleep -Milliseconds 400
  Set-Button $false
  Assert-Line 'I' $whirlLog $from 'drag drop files=1'
  Send-Keys 'alt+q' 'up'
  Assert-Line 'I' $whirlLog $from 'convert done converted=1 failed=0' 30000
  Assert-Line 'I' $whirlLog $from 'close reason=done'
  if ((Read-Log $whirlLog).Substring($from) -match 'close reason=release') { $failures.Add('I letting go after the drop closed the wheel') }
  Stop-Process -Id $source.Id

  # J: dropped in the middle and let go, the wheel waits: scrolled to another page, then picked.
  Start-Sleep -Seconds 2
  $paged = 'j1.json', 'j2.json' | ForEach-Object { Join-Path $folder $_ }
  $paged | ForEach-Object { Set-Content -LiteralPath $_ '{"a":1}' -NoNewline }
  $source = Start-Source $paged
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag 'J' $from (Read-Log $sourceLog).Length -phase 'down'
  Move-Mouse 400 390
  Assert-Line 'J' $whirlLog $from 'menu pages=[2-9]' 30000
  Start-Sleep -Milliseconds 500
  Set-Button $false
  Assert-Line 'J' $whirlLog $from 'drag drop files=2'
  Send-Keys 'alt+q' 'up'
  Start-Sleep -Milliseconds 700
  $mark = (Read-Log $whirlLog).Length
  & (Join-Path $PSScriptRoot 'mouse.ps1') -Turn -120
  Assert-Line 'J' $whirlLog $mark 'state session='
  Send-Keys 'right'
  Send-Keys 'enter'
  Start-Sleep -Milliseconds 300
  # A second Enter takes the first choice of an entry that has a ring.
  Send-Keys 'enter'
  Assert-Line 'J' $whirlLog $from 'run kind=convert' 10000
  if ((Read-Log $whirlLog).Substring($from) -match 'close reason=release') { $failures.Add('J letting go after the drop closed the wheel') }
  Stop-Process -Id $source.Id

  # The wheel takes the drag by itself from here on.
  Remove-Item Env:WHIRL_E2E_BY_HAND
  function Restart-Whirl($pick) {
    Stop-Process -Id $script:whirl.Id
    $script:whirl.WaitForExit()
    Set-Pick $pick
    $from = (Read-Log $whirlLog).Length
    $script:whirl = Start-Process (Resolve-Path 'target/release/whirl.exe') -PassThru
    if (-not (Wait-Line $whirlLog $from 'drop target installed windows=[1-9]' 30000)) { throw 'whirl installed no drop target' }
    Start-Sleep -Seconds 1
  }
  function Assert-Quiet($scenario, $from, $pattern, $what) {
    if ((Read-Log $whirlLog).Substring($from) -match $pattern) { $failures.Add("$scenario $what") }
  }
  # Starts a drag, taps or holds the shortcut and waits for the wheel to have taken the files.
  function Start-Taken($scenario, $file, $phase) {
    Start-Sleep -Seconds 2
    $script:source = Start-Source $file -behind
    $from = (Read-Log $whirlLog).Length
    $sourceFrom = (Read-Log $sourceLog).Length
    Start-FileDrag $scenario $from $sourceFrom -phase $phase
    Assert-Line $scenario $whirlLog $from 'drag drop files=1' | Out-Host
    Assert-Line $scenario $sourceLog $sourceFrom '(?m)^effect=Copy\r?$' | Out-Host
    Assert-Line $scenario $whirlLog $from 'menu pages=' 30000 | Out-Host
    Start-Sleep -Milliseconds 700
    $from
  }
  $auto = Join-Path $folder 'auto.json'
  Set-Content -LiteralPath $auto '{"a":1}' -NoNewline
  $made = Join-Path $folder 'auto.yaml'
  function Remove-Made { if (Test-Path -LiteralPath $made) { [IO.File]::Delete($made) } }

  Restart-Whirl 'quick'
  # K
  $from = Start-Taken 'K' $auto 'down'
  & (Join-Path $PSScriptRoot 'tap.ps1') 'alt+q' -Phase down -Repeat 2000 -Reset
  Start-Sleep -Milliseconds 500
  Assert-Quiet 'K' $from 'close reason=' 'the repeating shortcut closed the wheel'
  if (([regex]::Matches((Read-Log $whirlLog).Substring($from), 'open mode=')).Count -ne 1) { $failures.Add('K the repeating shortcut opened another wheel') }
  $at = Find-Label 'YAML'
  Move-Mouse $at[0] $at[1]
  Set-Button $false
  Start-Sleep -Milliseconds 700
  Assert-Quiet 'K' $from 'run kind=' 'the late release of the button picked'
  Send-Keys 'alt+q' 'up'
  Assert-Line 'K' $whirlLog $from 'convert done converted=1 failed=0' 30000
  Stop-Process -Id $source.Id
  Remove-Made

  # L
  $from = Start-Taken 'L' $auto 'down'
  # The note of the wheel before this one closes within $from.
  $mark = (Read-Log $whirlLog).Length
  Send-Keys 'alt+q' 'up'
  Start-Sleep -Milliseconds 700
  Assert-Quiet 'L' $mark 'close reason=|run kind=' 'letting go in the middle did something'
  Set-Button $false
  $at = Find-Label 'YAML'
  Move-Mouse $at[0] $at[1]
  Start-Sleep -Milliseconds 300
  Set-Button $true
  Set-Button $false
  Assert-Line 'L' $whirlLog $from 'convert done converted=1 failed=0' 30000
  Stop-Process -Id $source.Id
  Remove-Made

  Restart-Whirl 'manual'
  # M
  $from = Start-Taken 'M' $auto 'both'
  $at = Find-Label 'YAML'
  Move-Mouse $at[0] $at[1]
  Start-Sleep -Milliseconds 300
  Set-Button $false
  Start-Sleep -Milliseconds 700
  Assert-Quiet 'M' $from 'run kind=|close reason=' 'the late release of the button did something'
  Set-Button $true
  Set-Button $false
  Assert-Line 'M' $whirlLog $from 'convert done converted=1 failed=0' 30000
  Stop-Process -Id $source.Id
  Remove-Made

  # N
  Start-Sleep -Seconds 2
  $source = Start-Source $auto -behind
  $from = (Read-Log $whirlLog).Length
  $sourceFrom = (Read-Log $sourceLog).Length
  Start-FileDrag 'N' $from $sourceFrom 100 440 'link start'
  Assert-Line 'N' $whirlLog $from 'drag enter link'
  Assert-Line 'N' $whirlLog $from 'drag drop link'
  Assert-Line 'N' $sourceLog $sourceFrom '(?m)^link effect=(Copy|Link)\r?$'
  Set-Button $false
  Start-Sleep -Milliseconds 700
  Send-Keys 'esc'
  Assert-Line 'N' $whirlLog $from 'close reason=esc'
  Stop-Process -Id $source.Id
  if ((Read-Log $sourceLog) -match 'behind drop') { $failures.Add('K-N a drop reached the window behind') }

  # O
  Start-Sleep -Seconds 2
  # A folder of its own: a window that is opened comes to the front, one that is open may not.
  $taken = Join-Path $env:TEMP "whirl-explorer-take-$PID"
  New-Item -ItemType Directory -Force $taken | Out-Null
  $files = 'o1.json', 'o2.json' | ForEach-Object { Join-Path $taken $_ }
  $files | ForEach-Object { Set-Content -LiteralPath $_ "content of $_" }
  $hashes = $files | ForEach-Object { (Get-FileHash -LiteralPath $_).Hash }
  $from = (Read-Log $whirlLog).Length
  Start-Process explorer.exe $taken
  $item = Find-ExplorerItem 'whirl-explorer-take' 'o1*'
  if (-not $item) {
    $failures.Add('O no Explorer item')
  } else {
    $rect = $item.Current.BoundingRectangle
    Move-Mouse ([int]($rect.X + [Math]::Min(20, $rect.Width / 2))) ([int]($rect.Y + $rect.Height / 2))
    Set-Button $true
    Start-Sleep -Milliseconds 200
    Move-Mouse 500 420
    Send-Keys 'alt+q'
    Assert-Line 'O' $whirlLog $from 'drag drop files=1'
    Set-Button $false
    Start-Sleep -Seconds 2
    Send-Keys 'esc'
    foreach ($i in 0, 1) {
      if (-not (Test-Path -LiteralPath $files[$i]) -or (Get-FileHash -LiteralPath $files[$i]).Hash -ne $hashes[$i]) {
        $failures.Add("O changed or moved $(Split-Path $files[$i] -Leaf)")
      }
    }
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
Write-Host 'PASS: A, B, C, D, E, F, G, H, I, J, K, L, M, N, O'
