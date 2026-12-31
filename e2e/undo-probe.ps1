# Throwaway: which way of placing a file puts it on Explorer's own undo list?
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[ComImport, Guid("43826d1e-e718-42ee-bc55-a1e261c37bfe"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IShellItem {}
[ComImport, Guid("947aab5f-0a5c-4c13-b4d6-4bf7836fc9f8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFileOperation {
  void Advise(IntPtr sink, out uint cookie); void Unadvise(uint cookie);
  void SetOperationFlags(uint flags); void SetProgressMessage(IntPtr m); void SetProgressDialog(IntPtr d);
  void SetProperties(IntPtr p); void SetOwnerWindow(IntPtr h); void ApplyPropertiesToItem(IShellItem i);
  void ApplyPropertiesToItems(IntPtr i); void RenameItem(IShellItem i, string n, IntPtr s); void RenameItems(IntPtr i, string n);
  void MoveItem(IShellItem i, IShellItem folder, [MarshalAs(UnmanagedType.LPWStr)] string name, IntPtr sink);
  void MoveItems(IntPtr i, IShellItem f);
  void CopyItem(IShellItem i, IShellItem folder, [MarshalAs(UnmanagedType.LPWStr)] string name, IntPtr sink);
  void CopyItems(IntPtr i, IShellItem f); void DeleteItem(IShellItem i, IntPtr s); void DeleteItems(IntPtr i);
  void NewItem(IShellItem f, uint attr, string name, string tmpl, IntPtr s);
  void PerformOperations();
}
public static class Op {
  [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
  static extern void SHCreateItemFromParsingName(string path, IntPtr bc, ref Guid iid, out IShellItem item);
  static IShellItem Item(string path) { var iid = typeof(IShellItem).GUID; IShellItem i; SHCreateItemFromParsingName(path, IntPtr.Zero, ref iid, out i); return i; }
  public static void Run(bool move, string[] from, string folder, uint flags) {
    var op = (IFileOperation)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("3ad05575-8857-4850-9277-11b85bdb8e09")));
    op.SetOperationFlags(flags);
    foreach (var f in from) {
      if (move) op.MoveItem(Item(f), Item(folder), System.IO.Path.GetFileName(f), IntPtr.Zero);
      else op.CopyItem(Item(f), Item(folder), System.IO.Path.GetFileName(f), IntPtr.Zero);
    }
    op.PerformOperations();
  }
}
public static class U {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder n, int max);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder n, int max);
}
'@
$shell = New-Object -ComObject Shell.Application
$out = Join-Path $PSScriptRoot 'out'
New-Item -ItemType Directory -Force $out | Out-Null

function Key([byte[]]$vks) {
  foreach ($v in $vks) { [U]::keybd_event($v, 0, 0, [UIntPtr]::Zero) }
  foreach ($v in $vks[($vks.Count - 1)..0]) { [U]::keybd_event($v, 0, 2, [UIntPtr]::Zero) }
}
function Front {
  $h = [U]::GetForegroundWindow(); $c = [System.Text.StringBuilder]::new(256); $t = [System.Text.StringBuilder]::new(256)
  [U]::GetClassNameW($h, $c, 256) | Out-Null; [U]::GetWindowTextW($h, $t, 256) | Out-Null
  "$c '$t'"
}
function Shot($name) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $bmp = [System.Drawing.Bitmap]::new($b.Width, $b.Height); $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.X, $b.Y, 0, 0, $bmp.Size); $bmp.Save((Join-Path $out "$name.png")); $g.Dispose(); $bmp.Dispose()
}
function Open-Window($folder) {
  Start-Process explorer.exe "`"$folder`""
  $until = (Get-Date).AddSeconds(30)
  do {
    Start-Sleep -Milliseconds 300
    $w = $shell.Windows() | Where-Object { try { $_.Document.Folder.Self.Path -eq $folder } catch { $false } } | Select-Object -First 1
  } while (-not $w -and (Get-Date) -lt $until)
  if (-not $w) { throw "no Explorer window for $folder" }
  [U]::SetForegroundWindow([IntPtr]$w.HWND) | Out-Null
  Start-Sleep -Seconds 2
  $w
}
# The Explorer process's own Shell.Application: what it does is done inside explorer.exe.
function Get-Inside($window) { $window.Document.Application }
function Menu-Names {
  # The background menu of the folder view names what Undo would undo.
  Key 0x10, 0x79
  Start-Sleep -Seconds 2
  $items = [System.Windows.Automation.AutomationElement]::RootElement.FindAll('Descendants',
    [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::MenuItem))
  $names = @($items | ForEach-Object { $_.Current.Name } | Where-Object { $_ -match 'Undo|Redo' })
  Key 0x1B
  Start-Sleep -Milliseconds 500
  $names -join ' | '
}
function List($folder) { (Get-ChildItem -LiteralPath $folder -Force -Recurse | ForEach-Object { $_.FullName.Substring($folder.Length + 1) }) -join ', ' }

# FOF_ALLOWUNDO, FOFX_ADDUNDORECORD, silent, no confirmation, no error box, rename on collision
$undo = [uint32](0x40 -bor 0x20000000 -bor 0x4 -bor 0x10 -bor 0x400 -bor 0x8)
$cases = 'control-paste', 'own-copy', 'own-move', 'inside-copy', 'inside-move'
foreach ($case in $cases) {
  Write-Host "=== $case"
  $dir = Join-Path $env:USERPROFILE "undo-probe\$case"
  $staging = Join-Path $dir '.whirl-tmp-1-0'
  $elsewhere = Join-Path $env:TEMP "undo-probe-src-$case"
  New-Item -ItemType Directory -Force $dir, $elsewhere | Out-Null
  Set-Content (Join-Path $dir 'original.txt') 'original'
  if ($case -ne 'control-paste') {
    New-Item -ItemType Directory -Force $staging | Out-Null
    (Get-Item $staging -Force).Attributes = 'Directory'
  }
  $from = if ($case -eq 'control-paste') { $elsewhere } else { $staging }
  $files = 'one.txt', 'two.txt' | ForEach-Object { $p = Join-Path $from $_; Set-Content $p $_; Set-Content -LiteralPath $p -Stream Zone.Identifier "[ZoneTransfer]`r`nZoneId=3"; $p }
  $window = Open-Window $dir
  Write-Host "front: $(Front)"
  switch ($case) {
    'control-paste' {
      $list = [System.Collections.Specialized.StringCollection]::new(); $files | ForEach-Object { $list.Add($_) | Out-Null }
      [System.Windows.Forms.Clipboard]::SetFileDropList($list)
      Key 0x11, 0x56
    }
    'own-copy' { [Op]::Run($false, $files, $dir, $undo) }
    'own-move' { [Op]::Run($true, $files, $dir, $undo) }
    default {
      $target = (Get-Inside $window).NameSpace($dir)
      foreach ($f in $files) {
        if ($case -eq 'inside-copy') { $target.CopyHere($f, 0x454) } else { $target.MoveHere($f, 0x454) }
      }
    }
  }
  Start-Sleep -Seconds 3
  if ($case -ne 'control-paste') { Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue }
  Write-Host "placed: $(List $dir)"
  Write-Host "stream: $(Get-Content -LiteralPath (Join-Path $dir 'one.txt') -Stream Zone.Identifier -ErrorAction SilentlyContinue)"
  [U]::SetForegroundWindow([IntPtr]$window.HWND) | Out-Null
  Start-Sleep -Seconds 1
  Write-Host "menu: $(Menu-Names)"
  Write-Host "front: $(Front)"
  Key 0x11, 0x5A
  Start-Sleep -Seconds 4
  Write-Host "front after ctrl+z: $(Front)"
  Shot $case
  Write-Host "after ctrl+z: $(List $dir)"
  Write-Host "staging back: $(Test-Path $staging)"
  Key 0x1B
  $window.Quit()
  Start-Sleep -Seconds 2
}
