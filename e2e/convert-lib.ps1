# Shared by the converter tests. Dot-source it after drag-lib.ps1, with $pictures set to the folder
# screen pictures go to.
function Get-Names($folder) {
  (Get-ChildItem -LiteralPath $folder -Force | Sort-Object Name | ForEach-Object Name) -join ','
}

# Every file under a folder, with its hash.
function Get-Tree($folder) {
  (Get-ChildItem -LiteralPath $folder -Recurse -Force | Sort-Object FullName | ForEach-Object {
      $name = $_.FullName.Substring($folder.Length + 1)
      if ($_.PSIsContainer) { $name } else { "$name $((Get-FileHash -LiteralPath $_.FullName).Hash)" }
    }) -join '; '
}

# The class of the window in front: Explorer's own, the desktop, or a question box.
function Get-Front {
  $name = New-Object System.Text.StringBuilder 128
  [W.U]::GetClassNameW([W.U]::GetForegroundWindow(), $name, 128) | Out-Null
  "$name"
}

# Ctrl+Z in what is in front, then the folder has to read as $expected, with no question asked.
function Send-Undo($what, $folder, $expected, $front, [switch]$gone) {
  Assert-Equal "$what in front" $true ((Get-Front) -match $front)
  Send-Keys 'ctrl+z'
  $until = (Get-Date).AddSeconds(15)
  do { Start-Sleep -Milliseconds 300 } while ((Get-Tree $folder) -ne $expected -and (Get-Date) -lt $until)
  Start-Sleep -Seconds 2
  Assert-Equal "$what after Ctrl+Z" $expected (Get-Tree $folder)
  # Explorer keeps its entry when Whirl's own undo was first. There is no way to take it back out,
  # and Explorer then says that the item is not there. Nothing is touched; Escape closes it.
  if ($gone -and (Get-Front) -notmatch $front) {
    Write-Host "$what Explorer's message: $(Get-Front)"
    Save-Screen "message-$what.png"
    Send-Keys 'esc'
    Start-Sleep -Seconds 2
    Assert-Equal "$what after the message" $expected (Get-Tree $folder)
  }
  Assert-Equal "$what no question box" $true ((Get-Front) -match $front)
}

# Ctrl+Z in a real Explorer window on $folder, which has to be a long path.
function Undo-InExplorer($what, $folder, $expected, [switch]$gone) {
  $shell = New-Object -ComObject Shell.Application
  Start-Process explorer.exe "`"$folder`""
  $until = (Get-Date).AddSeconds(30)
  do {
    Start-Sleep -Milliseconds 300
    $window = $shell.Windows() | Where-Object { try { $_.Document.Folder.Self.Path -eq $folder } catch { $false } } | Select-Object -First 1
  } while (-not $window -and (Get-Date) -lt $until)
  if (-not $window) { $failures.Add("$what no Explorer window"); return }
  [W.U]::SetForegroundWindow([IntPtr]$window.HWND) | Out-Null
  Start-Sleep -Seconds 2
  Send-Undo $what $folder $expected '^CabinetWClass$' -gone:$gone
  Save-Screen "explorer-$what.png"
  $window.Quit()
  Start-Sleep -Seconds 1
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
  # Once in a fresh profile Whirl takes the shipped apps' icons, with the converter, 10 s after
  # it starts. That has to be over before converter processes are counted.
  $mark = Join-Path $env:APPDATA 'Whirl\icons\upgraded'
  $until = (Get-Date).AddSeconds(60)
  while (-not (Test-Path -LiteralPath $mark) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 200 }
  if (-not (Test-Path -LiteralPath $mark)) { throw 'whirl never took the app icons' }
  $process
}

function Start-Source($paths, [switch]$behind) {
  $from = (Read-Log $sourceLog).Length
  $extra = @(if ($behind) { '-Behind' })
  $process = Start-Process powershell -PassThru -ArgumentList $(@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-File', "`"$(Join-Path $PSScriptRoot 'drag-source.ps1')`"", '-Files', "`"$($paths -join ';')`"") + $extra)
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

# The names the last state line of an e2e build puts on the wheel, in order.
function Get-Labels {
  $line = (Read-Log $whirlLog) -split "`n" | Where-Object { $_ -match ' state session=' } | Select-Object -Last 1
  if ($line -match ' at=\[(.*)\]') { ($Matches[1] -split ';' | Where-Object { $_ } | ForEach-Object { ($_ -split '@')[0] }) -join ',' }
}
