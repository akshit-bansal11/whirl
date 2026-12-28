# Closes the settings window the moment the flag file appears, and says whether the edit had
# already been saved by then. Started ahead of the edit, so that no start-up time is in between.
param([Parameter(Mandatory)][string]$Flag, [Parameter(Mandatory)][string]$Config, [Parameter(Mandatory)][string]$Text)
Add-Type -Namespace W -Name C -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr h, uint msg, System.IntPtr w, System.IntPtr l);
'@
[Console]::Out.WriteLine('ready')
while (-not (Test-Path -LiteralPath $Flag)) { Start-Sleep -Milliseconds 5 }
$saved = ([string](Get-Content -LiteralPath $Config -Raw)).Contains($Text)
$window = [W.C]::FindWindow([NullString]::Value, 'Whirl settings')
$posted = [W.C]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
[Console]::Out.WriteLine("posted=$posted saved-before-close=$saved")
