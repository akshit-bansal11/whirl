param([string]$Keys = 'alt+q')
Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);'
$map = @{ alt=0x12; ctrl=0x11; shift=0x10; q=0x51; esc=0x1B; enter=0x0D }
$vks = @($Keys.Split('+') | ForEach-Object { $map[$_] })
foreach($v in $vks){ [W.K]::keybd_event($v,0,0,[UIntPtr]::Zero) }
[array]::Reverse($vks)
foreach($v in $vks){ [W.K]::keybd_event($v,0,2,[UIntPtr]::Zero) }
