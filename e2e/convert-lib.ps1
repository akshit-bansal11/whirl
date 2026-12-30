# Shared by the converter tests. Dot-source it after drag-lib.ps1, with $pictures set to the folder
# screen pictures go to.
function Get-Names($folder) {
  (Get-ChildItem -LiteralPath $folder -Force | Sort-Object Name | ForEach-Object Name) -join ','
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
