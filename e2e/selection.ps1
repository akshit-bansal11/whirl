# A topmost window holding made-up text, for the smoke test to select.
Add-Type -AssemblyName PresentationFramework
$box = New-Object System.Windows.Controls.TextBox
$box.Text = 'qqqq'
$window = New-Object System.Windows.Window -Property @{
    Title = 'Selection sample'; Left = 0; Top = 0; Width = 400; Height = 240; Topmost = $true; Content = $box
}
$window.Add_ContentRendered({ [void]$box.Focus() })
[void]$window.ShowDialog()
