# Moves the pointer and clicks or turns the mouse wheel, in one go: a click lands before the
# pointer has rested long enough to count as a hover.
param([int]$X = -1, [int]$Y = -1, [switch]$Click, [int]$Turn = 0, [int]$Times = 1)
Add-Type -Namespace W -Name Mouse -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, int data, System.UIntPtr extra);'
if ($X -ge 0) {
  [void][W.Mouse]::SetCursorPos($X, $Y)
  [W.Mouse]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
}
if ($Click) {
  [W.Mouse]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  [W.Mouse]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
# A touch pad sends many small turns close together.
if ($Turn -ne 0) {
  foreach ($i in 1..$Times) {
    [W.Mouse]::mouse_event(0x0800, 0, 0, $Turn, [UIntPtr]::Zero)
    if ($Times -gt 1) { Start-Sleep -Milliseconds 10 }
  }
}
