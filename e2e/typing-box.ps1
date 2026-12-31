# A topmost window with one field, for the typing test. What the field holds is kept in $Out.
#   plain: an ordinary text box. edit: a Win32 password edit (ES_PASSWORD).
#   secret: a WPF password box, which only UI Automation can tell for what it is.
param([ValidateSet('plain', 'edit', 'secret')][string]$Kind, [Parameter(Mandatory)][string]$Out)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, PresentationFramework
[IO.File]::WriteAllText($Out, '')
if ($Kind -eq 'secret') {
  $box = New-Object System.Windows.Controls.PasswordBox
  $window = New-Object System.Windows.Window -Property @{
    Title = 'Typing sample'; Left = 0; Top = 0; Width = 400; Height = 200; Topmost = $true; Content = $box
  }
  $window.Add_ContentRendered({ [void]$box.Focus() })
  $timer = New-Object System.Windows.Threading.DispatcherTimer
  $timer.Interval = [TimeSpan]::FromMilliseconds(100)
  $timer.Add_Tick({ [IO.File]::WriteAllText($Out, $box.Password) })
  $timer.Start()
  [void]$window.ShowDialog()
} else {
  $form = New-Object System.Windows.Forms.Form -Property @{ Text = 'Typing sample'; TopMost = $true; StartPosition = 'Manual' }
  $form.Location = New-Object System.Drawing.Point 0, 0
  $form.Size = New-Object System.Drawing.Size 400, 200
  $box = New-Object System.Windows.Forms.TextBox -Property @{ Multiline = ($Kind -eq 'plain'); Dock = 'Fill' }
  if ($Kind -eq 'edit') { $box.UseSystemPasswordChar = $true }
  $form.Controls.Add($box)
  $timer = New-Object System.Windows.Forms.Timer -Property @{ Interval = 100 }
  # What reached the field, for the log of a run that failed.
  $seen = "$Out.keys"
  [IO.File]::WriteAllText($seen, '')
  $box.Add_KeyDown({ param($s, $e) [IO.File]::AppendAllText($seen, "down $($e.KeyData); clipboard '$([System.Windows.Forms.Clipboard]::GetText())'`n") })
  $box.Add_GotFocus({ [IO.File]::AppendAllText($seen, "got focus`n") })
  $box.Add_LostFocus({ [IO.File]::AppendAllText($seen, "lost focus`n") })
  $timer.Add_Tick({ [IO.File]::WriteAllText($Out, $box.Text) })
  $timer.Start()
  [void]$form.ShowDialog()
}
