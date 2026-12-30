# Real conversions of real files, dragged onto the wheel. Needs an e2e build of whirl, with
# whirl-convert.exe and whirl-media.exe beside it. Every run is undone again, and the originals
# keep their hashes.
#   -Part files: pictures, PDF, documents, sheets, archives and the Converter tab.
#   -Part media: video, sound and Cancel.
param([Parameter(Mandatory)][ValidateSet('files', 'media')][string]$Part)
. (Join-Path $PSScriptRoot 'drag-lib.ps1')
Add-Type -AssemblyName System.Drawing, System.IO.Compression, System.IO.Compression.FileSystem

$pictures = Join-Path $out "real-$Part"
New-Item -ItemType Directory -Force $pictures | Out-Null
$work = Join-Path $env:TEMP "whirl-real-$PID"
New-Item -ItemType Directory -Force $work | Out-Null
$media = (Resolve-Path 'target/release/whirl-media.exe').Path
$config = Join-Path $env:APPDATA 'Whirl/config.json'
. (Join-Path $PSScriptRoot 'convert-lib.ps1')
Set-Pick 'manual'

function New-Case($name) {
  $folder = Join-Path $work $name
  New-Item -ItemType Directory -Force $folder | Out-Null
  $folder
}

# A picture with noise, so that a lossy format has something to lose.
function New-Picture($path, $format) {
  $bitmap = [System.Drawing.Bitmap]::new(320, 240)
  $random = [Random]::new(1)
  foreach ($x in 0..319) {
    foreach ($y in 0..239) {
      $bitmap.SetPixel($x, $y, [System.Drawing.Color]::FromArgb($random.Next(256), ($x % 256), ($y % 256)))
    }
  }
  $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::$format)
  $bitmap.Dispose()
}

function New-Zip($path, [hashtable]$entries) {
  $zip = [System.IO.Compression.ZipFile]::Open($path, 'Create')
  foreach ($name in $entries.Keys) {
    $writer = [System.IO.StreamWriter]::new($zip.CreateEntry($name).Open())
    $writer.Write($entries[$name])
    $writer.Dispose()
  }
  $zip.Dispose()
}

function New-Docx($path) {
  New-Zip $path @{
    '[Content_Types].xml' = '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'
    '_rels/.rels' = '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>'
    'word/document.xml' = '<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>A line of the document.</w:t></w:r></w:p></w:body></w:document>'
  }
}

# One page with one filled square.
function New-Pdf($path) {
  $objects = @(
    '<</Type/Catalog/Pages 2 0 R>>',
    '<</Type/Pages/Kids[3 0 R]/Count 1>>',
    '<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Contents 4 0 R>>',
    "<</Length 18>>stream`n20 20 100 100 re f`nendstream"
  )
  $text = "%PDF-1.4`n"
  $places = foreach ($i in 0..3) {
    $text.Length
    $text += "$($i + 1) 0 obj`n$($objects[$i])`nendobj`n"
  }
  $xref = $text.Length
  $text += "xref`n0 5`n0000000000 65535 f `n" + (($places | ForEach-Object { '{0:D10} 00000 n ' -f $_ }) -join "`n") + "`ntrailer`n<</Size 5/Root 1 0 R>>`nstartxref`n$xref`n%%EOF`n"
  [System.IO.File]::WriteAllText($path, $text, [System.Text.Encoding]::ASCII)
}

# A second of a tone, 16 bit mono.
function New-Wav($path) {
  $writer = [System.IO.BinaryWriter]::new([System.IO.File]::Create($path))
  $writer.Write([char[]]'RIFF'); $writer.Write([int]96036); $writer.Write([char[]]'WAVEfmt ')
  $writer.Write([int]16); $writer.Write([int16]1); $writer.Write([int16]1); $writer.Write([int]48000)
  $writer.Write([int]96000); $writer.Write([int16]2); $writer.Write([int16]16)
  $writer.Write([char[]]'data'); $writer.Write([int]96000)
  foreach ($i in 0..47999) { $writer.Write([int16](8000 * [Math]::Sin($i / 17))) }
  $writer.Dispose()
}

function New-Video($path, $seconds, $size) {
  & $media -hide_banner -nostdin -loglevel error -y -filter_complex "testsrc2=s=${size}:r=25:d=${seconds}[v];sine=r=48000:d=${seconds}[a]" -map '[v]' -map '[a]' -c:v mpeg4 -q:v 3 -c:a aac $path
  if ($LASTEXITCODE -ne 0) { throw "no sample video $path" }
}

# A blue 320x240 video with a red top left corner.
function New-Corner($path, [string[]]$codec) {
  & $media -hide_banner -nostdin -loglevel error -y -filter_complex 'color=c=blue:s=320x240:r=25:d=1[b];color=c=red:s=80x60:r=25:d=1[r];[b][r]overlay=0:0,format=yuv420p[v];sine=r=48000:d=1[a]' -map '[v]' -map '[a]' @codec $path
  if ($LASTEXITCODE -ne 0) { throw "no sample video $path" }
}

# Turns a video and looks at the first picture as a player shows it: its size and the red corner.
function Test-Rotate($source, $option, $size, $corner) {
  $what = "rotate $option $(Split-Path $source -Leaf)"
  Write-Host "--- $what"
  $folder = New-Case "turn-$([guid]::NewGuid())"
  # The settings line, from a file: a pipe of PowerShell 5 may put a byte order mark before it.
  $settings = Join-Path $folder '..\settings.json'
  [System.IO.File]::WriteAllText($settings, "{}`n")
  $run = Start-Process (Resolve-Path 'target/release/whirl-convert.exe').Path -NoNewWindow -Wait -PassThru -RedirectStandardInput $settings -ArgumentList "run --to rotate --option $option --out `"$folder`" -- `"$source`""
  Assert-Equal "$what exit" 0 $run.ExitCode
  $made = @(Get-ChildItem -LiteralPath $folder -File)
  if ($made.Count -ne 1) { Assert-Equal "$what new files" 1 $made.Count; return }
  $png = Join-Path $folder 'first.png'
  & $media -hide_banner -nostdin -loglevel error -y -i $made[0].FullName -frames:v 1 -update 1 $png
  $bitmap = [System.Drawing.Bitmap]::new($png)
  Assert-Equal "$what size" $size "$($bitmap.Width)x$($bitmap.Height)"
  $red = foreach ($x in 10, ($bitmap.Width - 11)) {
    foreach ($y in 10, ($bitmap.Height - 11)) {
      $pixel = $bitmap.GetPixel($x, $y)
      if ($pixel.R -gt 150 -and $pixel.B -lt 100) { "$(if ($x -eq 10) { 'left' } else { 'right' }) $(if ($y -eq 10) { 'top' } else { 'bottom' })" }
    }
  }
  $bitmap.Dispose()
  Assert-Equal "$what red corner" $corner ($red -join ', ')
}

# Every file under a folder, with its hash.
function Get-Tree($folder) {
  (Get-ChildItem -LiteralPath $folder -Recurse -Force | Sort-Object FullName | ForEach-Object {
      $name = $_.FullName.Substring($folder.Length + 1)
      if ($_.PSIsContainer) { $name } else { "$name $((Get-FileHash -LiteralPath $_.FullName).Hash)" }
    }) -join '; '
}

# Drags the files onto the wheel and waits for its menu. Returns where the log was then.
function Start-Drag($what, $files) {
  $script:source = Start-Source $files
  $from = (Read-Log $whirlLog).Length
  Start-FileDrag $what $from (Read-Log $sourceLog).Length
  Move-Mouse 400 390
  Assert-Line $what $whirlLog $from 'menu pages=\d' 30000 | Out-Host
  Start-Sleep -Milliseconds 500
  $from
}

# One conversion: drop on the slot (and take a choice), check what is new, undo, check again.
function Test-Conversion($what, $folder, $files, $slot, $new, [scriptblock]$check, $choice, [switch]$pages) {
  Write-Host "--- $what"
  $before = Get-Tree $folder
  $names = @(Get-ChildItem -LiteralPath $folder -Force | ForEach-Object Name)
  $from = Start-Drag $what $files
  if ($pages) { Save-Screen "wheel-$what-drag.png" }
  $at = Find-Label $slot
  Move-Mouse $at[0] $at[1]
  Start-Sleep -Milliseconds 400
  Set-Button $false
  Assert-Line $what $whirlLog $from 'drag drop files=\d'
  if ($choice) {
    Start-Sleep -Milliseconds 500
    Invoke-Click $choice
  }
  Assert-Line $what $whirlLog $from 'convert done converted=\d+ failed=0' 120000
  Start-Sleep -Milliseconds 700
  $made = @(Get-ChildItem -LiteralPath $folder -Force | Where-Object { $names -notcontains $_.Name } | Sort-Object Name)
  Assert-Equal "$what new files" $new (($made | ForEach-Object Name) -join ',')
  if ($check -and $made) { Assert-Equal "$what result" $true ([bool](& $check $made)) }
  Assert-NoConverter $what
  Invoke-Click 'Undo'
  Assert-Line $what $whirlLog $from 'undo done failed=0' 30000
  Assert-Line $what $whirlLog $from 'close reason=' 20000
  Assert-Equal "$what after undo" $before (Get-Tree $folder)
  Stop-Process -Id $script:source.Id
}

function Test-Start($file, $text) {
  $bytes = [System.IO.File]::ReadAllBytes($file.FullName)
  $bytes.Length -ge $text.Length -and [System.Text.Encoding]::GetEncoding(28591).GetString($bytes, 0, $text.Length) -ceq $text
}

function Test-Webp($file) {
  (Test-Start $file 'RIFF') -and [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($file.FullName), 8, 4) -eq 'WEBP'
}

# Sets the WEBP quality on the Converter page, as a person does, and waits until it is saved.
function Set-WebpQuality($value) {
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  $app = Start-Process (Resolve-Path 'target/release/whirl.exe') -ArgumentList '--settings' -PassThru
  $scope = [System.Windows.Automation.TreeScope]::Descendants
  $named = { param($root, $property, $wanted) $root.FindFirst($scope, [System.Windows.Automation.PropertyCondition]::new($property, $wanted)) }
  $until = (Get-Date).AddSeconds(30)
  do {
    Start-Sleep -Milliseconds 200
    $hwnd = [W.U]::FindWindowW('WhirlSettings', [NullString]::Value)
  } while ($hwnd -eq [IntPtr]::Zero -and (Get-Date) -lt $until)
  [W.U]::SetForegroundWindow($hwnd) | Out-Null
  Add-Type -Namespace W -Name P -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);'
  # The controls are read as the settings test reads them: an option's label, then its field.
  Add-Type -Namespace W -Name C -UsingNamespace System.Collections.Generic -MemberDefinition @'
delegate bool Each(System.IntPtr hwnd, System.IntPtr lparam);
[DllImport("user32.dll")] static extern bool EnumChildWindows(System.IntPtr parent, Each each, System.IntPtr lparam);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(System.IntPtr hwnd, System.Text.StringBuilder text, int max);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr hwnd);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr SendMessageW(System.IntPtr hwnd, uint msg, System.IntPtr w, string l);
public static List<System.IntPtr> Children(System.IntPtr parent) {
  var found = new List<System.IntPtr>();
  EnumChildWindows(parent, (hwnd, l) => { found.Add(hwnd); return true; }, System.IntPtr.Zero);
  return found;
}
'@
  $edit = $null
  # The page is opened on the left, and the option is under "All options". Each is pressed once.
  $presses = [System.Collections.Generic.List[string]]@('Converter', 'All options')
  $until = (Get-Date).AddSeconds(30)
  do {
    Start-Sleep -Milliseconds 300
    $all = [W.C]::Children($hwnd)
    $labels = foreach ($control in $all) {
      $text = [System.Text.StringBuilder]::new(512)
      [W.C]::GetWindowTextW($control, $text, 512) | Out-Null
      if ([W.C]::IsWindowVisible($control)) { $text.ToString() } else { '' }
    }
    if ($presses.Count) {
      $at = [array]::IndexOf(@($labels), $presses[0])
      if ($at -ge 0) {
        [W.P]::PostMessageW($all[$at], 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        $presses.RemoveAt(0)
      }
    }
    for ($i = 0; $i -lt @($labels).Count - 1; $i++) {
      if (@($labels)[$i] -like 'WEBP: Quality*') { $edit = $all[$i + 1]; break }
    }
  } while (-not $edit -and (Get-Date) -lt $until)
  if (-not $edit) { throw "the Converter page has no WEBP quality among: $($labels -join ' | ')" }
  Save-Screen 'converter-tab.png'
  # An edit control tells its parent about this as about typing.
  [W.C]::SendMessageW($edit, 0x000C, [IntPtr]::Zero, "$value") | Out-Null
  $until = (Get-Date).AddSeconds(10)
  do { Start-Sleep -Milliseconds 200 } while ((Get-Content -LiteralPath $config -Raw) -notmatch 'webp\.quality' -and (Get-Date) -lt $until)
  Assert-Equal 'settings saved' $true ((Get-Content -LiteralPath $config -Raw) -match "`"webp\.quality`":\s*`"?$value\b")
  Stop-Process -Id $app.Id
  Start-Sleep -Seconds 1
}

$whirl = $null
$source = $null
try {
  if ($Part -eq 'files') {
    $jpg = New-Case 'jpg'
    New-Picture (Join-Path $jpg 'photo.jpg') 'Jpeg'
    $png = New-Case 'png'
    New-Picture (Join-Path $png 'one.png') 'Png'
    New-Picture (Join-Path $png 'two.png') 'Png'
    $two = (Join-Path $png 'one.png'), (Join-Path $png 'two.png')
    $csv = New-Case 'csv'
    Set-Content -LiteralPath (Join-Path $csv 'table.csv') "name,count`nbolt,4"
    $docx = New-Case 'docx'
    New-Docx (Join-Path $docx 'letter.docx')
    $pdf = New-Case 'pdf'
    New-Pdf (Join-Path $pdf 'page.pdf')
    $zip = New-Case 'zip'
    New-Zip (Join-Path $zip 'pack.zip') @{ 'inside.txt' = 'kept' }

    $script:plain = 0
    $whirl = Start-Whirl
    Test-Conversion 'jpg-webp' $jpg @(Join-Path $jpg 'photo.jpg') 'WEBP' 'photo.webp' { param($m) $script:plain = $m[0].Length; Test-Webp $m[0] } -pages
    Test-Conversion 'png-one-pdf' $png $two 'PDF' 'one.pdf' { param($m) (Test-Start $m[0] '%PDF') -and (Get-Content -LiteralPath $m[0].FullName -Raw) -match '/Count 2\b' } 'One PDF'
    Test-Conversion 'png-separate' $png $two 'PDF' 'one.pdf,two.pdf' { param($m) (Test-Start $m[0] '%PDF') -and (Test-Start $m[1] '%PDF') } 'Separate'
    Test-Conversion 'csv-xlsx' $csv @(Join-Path $csv 'table.csv') 'XLSX' 'table.xlsx' { param($m) Test-Start $m[0] 'PK' }
    Test-Conversion 'docx-pdf' $docx @(Join-Path $docx 'letter.docx') 'PDF' 'letter.pdf' { param($m) Test-Start $m[0] '%PDF' } -pages
    Test-Conversion 'pdf-jpg' $pdf @(Join-Path $pdf 'page.pdf') 'JPG' 'page.jpg' { param($m) $b = [System.Drawing.Image]::FromFile($m[0].FullName); $ok = $b.Width -gt 100; $b.Dispose(); $ok }
    Test-Conversion 'zip-extract' $zip @(Join-Path $zip 'pack.zip') 'Extract' 'pack' { param($m) (Get-Content -LiteralPath (Join-Path $m[0].FullName 'inside.txt') -Raw) -eq 'kept' }
    Stop-Process -Id $whirl.Id
    Start-Sleep -Seconds 2

    Set-WebpQuality 10
    $whirl = Start-Whirl
    Test-Conversion 'jpg-webp-quality-10' $jpg @(Join-Path $jpg 'photo.jpg') 'WEBP' 'photo.webp' { param($m) Write-Host "WEBP bytes: $script:plain by default, $($m[0].Length) at 10"; $m[0].Length -lt $script:plain }
  } else {
    $mp4 = New-Case 'mp4'
    New-Video (Join-Path $mp4 'clip.mp4') 2 '320x240'
    $wav = New-Case 'wav'
    New-Wav (Join-Path $wav 'tone.wav')
    $mid = New-Case 'mid'
    New-Video (Join-Path $mid 'mid.mp4') 60 '1280x720'
    $long = New-Case 'long'
    New-Video (Join-Path $long 'long.mp4') 600 '1280x720'

    $turn = New-Case 'turn'
    $plain = Join-Path $turn 'plain.mp4'
    New-Corner $plain '-c:v', 'mpeg4', '-c:a', 'aac'
    # Stored as a phone stores it: turned a quarter to the left when shown.
    $phone = Join-Path $turn 'phone.mp4'
    & $media -hide_banner -nostdin -loglevel error -y -display_rotation 90 -i $plain -c copy $phone
    $mkv = Join-Path $turn 'plain.mkv'
    New-Corner $mkv '-c:v', 'mpeg4', '-c:a', 'aac'
    $webm = Join-Path $turn 'plain.webm'
    New-Corner $webm '-c:v', 'libvpx-vp9', '-c:a', 'libopus'
    foreach ($video in $plain, $mkv, $webm) {
      Test-Rotate $video 'right' '240x320' 'right top'
      Test-Rotate $video 'left' '240x320' 'left bottom'
    }
    Test-Rotate $phone 'right' '320x240' 'left top'
    Test-Rotate $phone 'left' '320x240' 'right bottom'

    $whirl = Start-Whirl
    Test-Conversion 'mp4-gif' $mp4 @(Join-Path $mp4 'clip.mp4') 'GIF' 'clip.gif' { param($m) Test-Start $m[0] 'GIF89a' } -pages
    Test-Conversion 'wav-mp3' $wav @(Join-Path $wav 'tone.wav') 'MP3' 'tone.mp3' { param($m) $m[0].Length -gt 4000 }

    # Dropped straight on a format, the wheel has the keyboard: Escape closes it.
    Write-Host '--- escape during progress'
    $from = Start-Drag 'escape' @(Join-Path $mid 'mid.mp4')
    $at = Find-Label 'MP4 smaller'
    Move-Mouse $at[0] $at[1]
    Start-Sleep -Milliseconds 400
    Set-Button $false
    Assert-Line 'escape' $whirlLog $from 'run kind=convert' 10000
    Start-Sleep -Milliseconds 500
    Send-Keys 'esc'
    Assert-Line 'escape' $whirlLog $from 'close reason=esc'
    Assert-Line 'escape' $whirlLog $from 'close reason=esc[\s\S]*convert done converted=1 failed=0' 120000
    Start-Sleep -Seconds 1
    Assert-Equal 'escape: no note comes back' $false ((Read-Log $whirlLog).Substring($from) -match 'note=Some')
    Stop-Process -Id $script:source.Id

    Write-Host '--- escape on the result note'
    Start-Sleep -Seconds 2
    $from = Start-Drag 'escape-note' @(Join-Path $wav 'tone.wav')
    $at = Find-Label 'MP3'
    Move-Mouse $at[0] $at[1]
    Start-Sleep -Milliseconds 400
    Set-Button $false
    Assert-Line 'escape-note' $whirlLog $from 'convert done converted=1 failed=0' 60000
    Start-Sleep -Milliseconds 700
    # A click elsewhere leaves the note open and takes the keyboard away from it.
    Move-Mouse 900 100
    Set-Button $true
    Set-Button $false
    Start-Sleep -Milliseconds 500
    Send-Keys 'esc'
    Assert-Line 'escape-note' $whirlLog $from 'convert done[\s\S]*escape without the keyboard[\s\S]*close reason=esc'
    Stop-Process -Id $script:source.Id

    # Closed by the shortcut while converting: the note comes back by itself, without the
    # keyboard, and Escape still closes it.
    Write-Host '--- escape on a note that opened by itself'
    Start-Sleep -Seconds 2
    $from = Start-Drag 'escape-own' @(Join-Path $mid 'mid.mp4')
    $at = Find-Label 'MP4 smaller'
    Move-Mouse $at[0] $at[1]
    Start-Sleep -Milliseconds 400
    Set-Button $false
    Assert-Line 'escape-own' $whirlLog $from 'run kind=convert' 10000
    Start-Sleep -Milliseconds 500
    Send-Keys 'alt+q'
    Assert-Line 'escape-own' $whirlLog $from 'close reason=toggle'
    Assert-Line 'escape-own' $whirlLog $from 'note=Some' 120000
    Start-Sleep -Milliseconds 700
    Send-Keys 'esc'
    Assert-Line 'escape-own' $whirlLog $from 'note=Some[\s\S]*escape without the keyboard[\s\S]*close reason=esc'
    Stop-Process -Id $script:source.Id

    Write-Host '--- cancel'
    $before = Get-Tree $long
    $from = Start-Drag 'cancel' @(Join-Path $long 'long.mp4')
    $at = Find-Label 'MP4 smaller'
    Move-Mouse $at[0] $at[1]
    Start-Sleep -Milliseconds 400
    Set-Button $false
    Assert-Line 'cancel' $whirlLog $from 'run kind=convert' 10000
    $until = (Get-Date).AddSeconds(20)
    while (-not (Get-Process whirl-media -ErrorAction SilentlyContinue) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 100 }
    Start-Sleep -Seconds 2
    Assert-Equal 'cancel: the encoder runs' $true ([bool](Get-Process whirl-media -ErrorAction SilentlyContinue))
    # The hub cancels.
    Move-Mouse 400 380
    Set-Button $true
    Set-Button $false
    Assert-Line 'cancel' $whirlLog $from 'convert done converted=0' 30000
    Start-Sleep -Seconds 2
    Assert-Equal 'cancel: nothing left' $before (Get-Tree $long)
    Assert-NoConverter 'cancel'
  }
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
Write-Host "PASS: real conversions, $Part"
