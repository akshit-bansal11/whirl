# A drag source holding two files, and a second window that accepts drops. Run with -STA.
# -Files (separated by ';') replaces the two text files the source holds.
# -Behind adds a source of a link, and a window where the wheel opens that records a drop on it.
param([string]$Files, [switch]$Behind)
Add-Type -AssemblyName System.Windows.Forms,System.Drawing

$out = Join-Path $PSScriptRoot 'out'
New-Item -ItemType Directory -Force $out | Out-Null
$script:log = Join-Path $out 'source.log'
$script:a = Join-Path $out 'drag-a.json'
$script:b = Join-Path $out 'drag-b.json'
Set-Content -LiteralPath $script:a 'a'
Set-Content -LiteralPath $script:b 'b'
$script:held = if ($Files) { $Files -split ';' } else { $script:a, $script:b }

function Write-Line($text) {
  [System.IO.File]::AppendAllText($script:log, "$text`r`n")
}

function New-DragForm($x, $y, $w, $h, $color) {
  $form = New-Object System.Windows.Forms.Form
  $form.FormBorderStyle = 'None'
  $form.StartPosition = 'Manual'
  $form.TopMost = $true
  $form.Location = New-Object System.Drawing.Point($x, $y)
  $form.Size = New-Object System.Drawing.Size($w, $h)
  $form.BackColor = $color
  $form
}

$src = New-DragForm 20 20 160 120 ([System.Drawing.Color]::SteelBlue)
$mover = New-DragForm 20 200 160 120 ([System.Drawing.Color]::Firebrick)
$other = New-DragForm 820 20 180 180 ([System.Drawing.Color]::SeaGreen)
$other.AllowDrop = $true

$src.Add_MouseDown({
  $data = New-Object System.Windows.Forms.DataObject
  $data.SetData([System.Windows.Forms.DataFormats]::FileDrop, [string[]]@($script:held))
  Write-Line 'drag start'
  $effect = $src.DoDragDrop($data, [System.Windows.Forms.DragDropEffects]'Copy,Move,Link')
  Write-Line "effect=$effect"
})
# A source that allows only a move: the wheel must answer with nothing.
$mover.Add_MouseDown({
  $data = New-Object System.Windows.Forms.DataObject
  $data.SetData([System.Windows.Forms.DataFormats]::FileDrop, [string[]]@($script:a, $script:b))
  Write-Line 'move start'
  $effect = $mover.DoDragDrop($data, [System.Windows.Forms.DragDropEffects]'Move')
  Write-Line "move effect=$effect"
})
$other.Add_DragEnter({ $_.Effect = 'Copy' })
$other.Add_DragDrop({ Write-Line 'other drop' })
$link = New-DragForm 20 380 160 120 ([System.Drawing.Color]::Goldenrod)
$link.Add_MouseDown({
  $data = New-Object System.Windows.Forms.DataObject
  $data.SetData([System.Windows.Forms.DataFormats]::UnicodeText, 'https://example.com/video')
  Write-Line 'link start'
  $effect = $link.DoDragDrop($data, [System.Windows.Forms.DragDropEffects]'Copy,Link')
  Write-Line "link effect=$effect"
})
$under = New-DragForm 330 330 140 100 ([System.Drawing.Color]::Gray)
$under.AllowDrop = $true
$under.Add_DragEnter({ $_.Effect = 'Copy' })
$under.Add_DragDrop({ Write-Line 'behind drop' })
$src.Add_Shown({
  $mover.Show(); $other.Show()
  if ($Behind) { $link.Show(); $under.Show() }
  Write-Line 'shown'
})

[System.Windows.Forms.Application]::Run($src)
