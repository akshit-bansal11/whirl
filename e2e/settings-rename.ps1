# Types a new label for the selected slot into the real settings window, as a user would.
param([Parameter(Mandatory)][string]$Text)
$ErrorActionPreference = 'Stop'
Add-Type -Namespace W -Name C -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string cls, string title);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowEx(System.IntPtr parent, System.IntPtr after, string cls, string title);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr SendMessage(System.IntPtr h, uint msg, System.IntPtr w, string l);
'@
$none = [NullString]::Value
$window = [IntPtr]::Zero
$edit = [IntPtr]::Zero
$deadline = (Get-Date).AddSeconds(30)
while ($edit -eq [IntPtr]::Zero) {
  if ((Get-Date) -gt $deadline) { throw 'the settings window did not show the label field' }
  Start-Sleep -Milliseconds 100
  $window = [W.C]::FindWindow('WhirlSettings', $none)
  $form = [W.C]::FindWindowEx($window, [IntPtr]::Zero, 'WhirlSettingsForm', $none)
  $label = [W.C]::FindWindowEx($form, [IntPtr]::Zero, 'Static', 'Label')
  # The edit control after its label.
  if ($label -ne [IntPtr]::Zero) { $edit = [W.C]::FindWindowEx($form, $label, 'Edit', $none) }
}
# WM_SETTEXT
[void][W.C]::SendMessage($edit, 0xC, [IntPtr]::Zero, $Text)
