# Taps the keys together. With -Phase the press and the release can be sent apart.
param([string]$Keys = 'alt+q', [ValidateSet('both', 'down', 'up')][string]$Phase = 'both')
Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);'
$map = @{ a=0x41; alt=0x12; ctrl=0x11; shift=0x10; q=0x51; esc=0x1B; enter=0x0D; tab=0x09; up=0x26; right=0x27; down=0x28; pgup=0x21; pgdn=0x22; '1'=0x31; '6'=0x36; '7'=0x37; '8'=0x38 }
$vks = @($Keys.Split('+') | ForEach-Object { $map[$_] })
if ($Phase -ne 'up') { foreach($v in $vks){ [W.K]::keybd_event($v,0,0,[UIntPtr]::Zero) } }
[array]::Reverse($vks)
if ($Phase -ne 'down') { foreach($v in $vks){ [W.K]::keybd_event($v,0,2,[UIntPtr]::Zero) } }
