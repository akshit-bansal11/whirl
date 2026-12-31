# What Whirl types into other programs, with real windows and the real clipboard:
#   P: a paste arrives in an ordinary field, and the old text and file list are on the clipboard again.
#   S: a paste and a letter are refused in a password field, the clipboard unchanged.
#   C: a launched console is typed into. T: the same in Windows Terminal, where there is one.
#   O: another program's window that comes to the front during a launch gets nothing.
. (Join-Path $PSScriptRoot 'drag-lib.ps1')
$pictures = $out
. (Join-Path $PSScriptRoot 'convert-lib.ps1')
Add-Type -Namespace W -Name C -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();'

$work = Join-Path $env:TEMP 'whirl-typing'
New-Item -ItemType Directory -Force $work | Out-Null
$typed = Join-Path $work 'field.txt'
$copied = Join-Path $work 'copied.txt'
Set-Content -LiteralPath $copied 'a file on the clipboard'
$sleeper = Join-Path $work 'sleep.vbs'
Set-Content -LiteralPath $sleeper 'WScript.Sleep 20000'

# The first slots of the everyday wheel, each with a name and an action of this test.
function Set-Slots($items) {
  $config = Join-Path $env:APPDATA 'Whirl/config.json'
  $json = Get-Content -LiteralPath $config -Raw | ConvertFrom-Json
  $i = 0
  foreach ($label in $items.Keys) {
    $slot = $json.sets[0].slots[$i]
    $slot.label = $label
    $slot.body = @{ action = $items[$label] }
    $i++
  }
  [IO.File]::WriteAllText($config, (ConvertTo-Json $json -Depth 20))
}

# A test window in front, with the keyboard in its field.
function Start-Box($kind) {
  Remove-Item -LiteralPath $typed -ErrorAction SilentlyContinue
  # Its console is hidden, or it would be the window taken for the box.
  $box = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-ExecutionPolicy', 'Bypass', '-STA', '-File', "`"$(Join-Path $PSScriptRoot 'typing-box.ps1')`"", '-Kind', $kind, '-Out', "`"$typed`""
  $until = (Get-Date).AddSeconds(30)
  do {
    Start-Sleep -Milliseconds 500
    $window = [W.U]::FindWindowW([NullString]::Value, 'Typing sample')
    if ($window -ne [IntPtr]::Zero -and [W.U]::IsWindowVisible($window)) {
      [W.U]::SetCursorPos(200, 110) | Out-Null
      Set-Button $true
      Set-Button $false
    }
  } while (($window -eq [IntPtr]::Zero -or [W.U]::GetForegroundWindow() -ne $window) -and (Get-Date) -lt $until)
  Assert-Equal "$kind box in front" $true ($window -ne [IntPtr]::Zero -and [W.U]::GetForegroundWindow() -eq $window)
  Start-Sleep -Milliseconds 500
  $box
}

function Get-Typed { "$(Get-Content -LiteralPath $typed -Raw -ErrorAction SilentlyContinue)" }

# Opens the wheel in the middle of the screen and clicks the item. Returns where the log was.
function Invoke-Item($label) {
  Start-Sleep -Milliseconds 400
  [W.U]::SetCursorPos(512, 384) | Out-Null
  $from = (Read-Log $whirlLog).Length
  # Held until the wheel is there, as a hand does: Alt let go before Whirl has seen it would put the
  # window in front into its menu, and nothing typed would reach the field.
  Send-Keys 'alt+q' 'down'
  Assert-Line $label $whirlLog $from 'painted session='
  Send-Keys 'alt+q' 'up'
  Start-Sleep -Milliseconds 300
  Invoke-Click $label
  $from
}

function Close-Wheel {
  Start-Sleep -Milliseconds 300
  Send-Keys 'esc'
  Start-Sleep -Milliseconds 500
}

function Set-Held {
  $held = New-Object System.Windows.Forms.DataObject
  $held.SetText('keepme')
  $files = New-Object System.Collections.Specialized.StringCollection
  [void]$files.Add($copied)
  $held.SetFileDropList($files)
  [System.Windows.Forms.Clipboard]::SetDataObject($held, $true)
}

function Assert-Held($what) {
  Assert-Equal "$what clipboard text" 'keepme' ([System.Windows.Forms.Clipboard]::GetText())
  Assert-Equal "$what clipboard files" $copied (@([System.Windows.Forms.Clipboard]::GetFileDropList()) -join ',')
}

# A launch, a paste into what it opens and Enter: the file exists only if the console got them.
function Test-Console($label, $programs) {
  $done = Join-Path $work "$label.txt"
  Remove-Item -LiteralPath $done -ErrorAction SilentlyContinue
  $before = @(Get-Process $programs -ErrorAction SilentlyContinue).Id
  Invoke-Item $label | Out-Null
  $until = (Get-Date).AddSeconds(20)
  while (-not (Test-Path -LiteralPath $done) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 200 }
  Save-Screen "typing-$label.png"
  Assert-Equal "$label typed and run" $true (Test-Path -LiteralPath $done)
  Get-Process $programs -ErrorAction SilentlyContinue | Where-Object { $_.Id -notin $before } | Stop-Process -ErrorAction SilentlyContinue
  Close-Wheel
}

function Type-Line($launch, $label) {
  @{ kind = 'combo'; steps = @(
      @{ kind = 'run'; command = $launch },
      # With spaces, so that PowerShell takes it as cmd does.
      @{ kind = 'paste'; text = "echo typed > `"$(Join-Path $work "$label.txt")`"" },
      @{ kind = 'keys'; keys = 'enter' }) }
}

$terminal = [bool](Get-Command wt.exe -ErrorAction SilentlyContinue)
Set-Pick 'manual'
$items = [ordered]@{
  Put    = @{ kind = 'paste'; text = 'whirlpaste' }
  Letter = @{ kind = 'keys'; keys = 'a' }
  Shell  = Type-Line 'cmd' 'Shell'
  Term   = Type-Line 'wt' 'Term'
  Other  = @{ kind = 'combo'; steps = @(
      @{ kind = 'run'; command = "wscript.exe //B `"$sleeper`"" },
      @{ kind = 'paste'; text = 'stray' }) }
}
Set-Slots $items

$whirl = $null
$box = $null
try {
  $from = (Read-Log $whirlLog).Length
  $whirl = Start-Process (Resolve-Path 'target/release/whirl.exe') -PassThru
  if (-not (Wait-Line $whirlLog $from '\bready\b' 30000)) { throw 'whirl never logged ready' }
  Start-Sleep -Seconds 1

  # P
  Set-Held
  $box = Start-Box 'plain'
  Invoke-Item 'Put' | Out-Null
  Start-Sleep -Seconds 3
  Assert-Equal 'P pasted' 'whirlpaste' (Get-Typed)
  Write-Host "P field saw: $(Get-Content -LiteralPath "$typed.keys" -Raw)"
  Assert-Held 'P'
  Assert-Equal 'P given back out of history' $true ([System.Windows.Forms.Clipboard]::ContainsData('CanIncludeInClipboardHistory'))
  Save-Screen 'typing-pasted.png'
  Stop-Process -Id $box.Id

  # S
  foreach ($kind in 'edit', 'secret') {
    Set-Held
    $box = Start-Box $kind
    foreach ($label in 'Put', 'Letter') {
      $number = [W.C]::GetClipboardSequenceNumber()
      $from = Invoke-Item $label
      Assert-Line "S $kind $label" $whirlLog $from 'not typed: password field'
      Start-Sleep -Seconds 1
      Save-Screen "typing-$kind-$label.png"
      Assert-Equal "S $kind $label typed nothing" '' (Get-Typed)
      Assert-Equal "S $kind $label clipboard not written" $number ([W.C]::GetClipboardSequenceNumber())
      Close-Wheel
    }
    Assert-Held "S $kind"
    Stop-Process -Id $box.Id
  }

  # C
  Test-Console 'Shell' 'cmd'

  # T
  if ($terminal) {
    Test-Console 'Term' 'WindowsTerminal', 'OpenConsole', 'cmd', 'powershell'
  } else {
    Write-Host 'T not run: this system has no Windows Terminal'
  }

  # O
  Set-Held
  $from = Invoke-Item 'Other'
  Assert-Line 'O' $whirlLog $from 'run kind=combo'
  $box = Start-Box 'plain'
  Assert-Line 'O' $whirlLog $from 'run failed kind=combo' 10000
  Start-Sleep -Seconds 1
  Save-Screen 'typing-other.png'
  Assert-Equal 'O typed nothing' '' (Get-Typed)
  Assert-Held 'O'
  Close-Wheel
} finally {
  Send-Keys 'alt+q' 'up'
  if ($box) { Stop-Process -Id $box.Id -ErrorAction SilentlyContinue }
  if ($whirl) { Stop-Process -Id $whirl.Id -ErrorAction SilentlyContinue }
  Get-Process wscript -ErrorAction SilentlyContinue | Stop-Process -ErrorAction SilentlyContinue
}

if ($failures.Count) {
  Write-Host "typing FAILED:`n$($failures -join "`n")"
  Write-Host (Read-Log $whirlLog)
  exit 1
}
Write-Host 'typing ok'
