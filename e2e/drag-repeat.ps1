# One-off: scenario A of drag-drive.ps1 many times over, or opening times of two builds by turns.
param([string]$Mode = 'drag', [int]$Count = 40, [string]$Label = '', [string]$Old, [string]$New)
. (Join-Path $PSScriptRoot 'drag-lib.ps1')

function Start-Whirl($exe) {
  $from = (Read-Log $whirlLog).Length
  $process = Start-Process $exe -PassThru
  if (-not (Wait-Line $whirlLog $from '\bready\b' 30000)) { throw 'whirl never logged ready' }
  Start-Sleep -Milliseconds 1500
  $process
}
function Stop-Whirl($process) {
  Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
  $null = $process.WaitForExit(5000)
}

if ($Mode -eq 'opens') {
  $times = @{ $Old = @(); $New = @() }
  foreach ($round in 1..5) {
    foreach ($exe in $Old, $New) {
      $from = (Read-Log $whirlLog).Length
      $whirl = Start-Whirl $exe
      foreach ($i in 1..20) {
        foreach ($half in 1, 2) { Send-Keys 'alt+q'; Start-Sleep -Milliseconds 700 }
      }
      Stop-Whirl $whirl
      $times[$exe] += [regex]::Matches((Read-Log $whirlLog).Substring($from), 'painted session=\d+ ms=([0-9.]+)') |
        ForEach-Object { [double]$_.Groups[1].Value }
    }
  }
  foreach ($exe in $Old, $New) {
    $sorted = @($times[$exe] | Sort-Object)
    Write-Host ('RESULT opens {0}: n={1} median={2:N1} p95={3:N1}' -f $exe, $sorted.Count,
      $sorted[[int]($sorted.Count * 0.5)], $sorted[[int]($sorted.Count * 0.95)])
  }
  exit 0
}

$bad = 0; $harness = 0
foreach ($n in 1..$Count) {
  $failures.Clear()
  $whirl = $null; $source = $null
  try {
    $whirl = Start-Whirl (Resolve-Path 'target/release/whirl.exe')
    $sourceFrom = (Read-Log $sourceLog).Length
    $source = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-File', (Join-Path $PSScriptRoot 'drag-source.ps1')
    if (-not (Wait-Line $sourceLog $sourceFrom 'shown' 30000)) { throw 'the drag source never showed' }
    Start-Sleep -Milliseconds 500
    Move-Mouse 600 500
    $from = (Read-Log $whirlLog).Length
    Send-Keys 'alt+q'
    Assert-Line 'C' $whirlLog $from 'open mode=hotkey'
    Start-Sleep -Milliseconds 500
    Send-Keys 'esc'
    Assert-Line 'C' $whirlLog $from 'close reason='
    $from = (Read-Log $whirlLog).Length
    $sourceFrom = (Read-Log $sourceLog).Length
    Start-FileDrag 'A' $from $sourceFrom
    if ($failures.Count) { throw 'the drag wheel never opened' }
    Move-Mouse 500 380
    Start-Sleep -Milliseconds 300
    Show-Wheel 500 380
    Set-Button $false
    Assert-Line 'A' $whirlLog $from 'drag enter files=2'
    Assert-Line 'A' $whirlLog $from 'drag drop files=2'
    Assert-Line 'A' $sourceLog $sourceFrom '(?m)effect=Copy\r?$'
    if ($failures.Count) { $bad++; Write-Host "BAD run ${n}:"; Write-Host (Read-Log $whirlLog).Substring($from) }
  } catch {
    $harness++; Write-Host "HARNESS run ${n}: $_"
  } finally {
    Set-Button $false
    if ($source) { Stop-Process -Id $source.Id -Force -ErrorAction SilentlyContinue }
    if ($whirl) { Stop-Whirl $whirl }
  }
}
Write-Host "RESULT drag ${Label}: failures=$bad harness=$harness runs=$Count"
