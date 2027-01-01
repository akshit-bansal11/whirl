# Taps the keys together. With -Phase the press and the release can be sent apart.
# -Repeat goes on after the press: the last key repeats for that many milliseconds, as a held key
# does. -Reset taps an unused key before each repeat, which makes Windows forget the key was down.
param([string]$Keys = 'alt+q', [ValidateSet('both', 'down', 'up')][string]$Phase = 'both', [int]$Repeat = 0, [switch]$Reset)
Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);'
$map = @{ a=0x41; alt=0x12; ctrl=0x11; shift=0x10; q=0x51; z=0x5A; esc=0x1B; enter=0x0D; tab=0x09; up=0x26; right=0x27; down=0x28; pgup=0x21; pgdn=0x22; '1'=0x31; '6'=0x36; '7'=0x37; '8'=0x38 }
$vks = @($Keys.Split('+') | ForEach-Object { $map[$_] })
if ($Phase -ne 'up') { foreach($v in $vks){ [W.K]::keybd_event($v,0,0,[UIntPtr]::Zero) } }
if ($Repeat -gt 0) {
  $until = (Get-Date).AddMilliseconds($Repeat)
  Start-Sleep -Milliseconds 500
  do {
    if ($Reset) { [W.K]::keybd_event(0xE8,0,0,[UIntPtr]::Zero); [W.K]::keybd_event(0xE8,0,2,[UIntPtr]::Zero) }
    [W.K]::keybd_event($vks[-1],0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 33
  } while ((Get-Date) -lt $until)
}
[array]::Reverse($vks)
if ($Phase -ne 'down') { foreach($v in $vks){ [W.K]::keybd_event($v,0,2,[UIntPtr]::Zero) } }
