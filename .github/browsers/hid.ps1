# Mouse and keyboard of a Windows machine, as commands on standard input.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class H {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint c, uint t);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[void][H]::SetProcessDPIAware(); $z = [UIntPtr]::Zero; $held = 'left'
$s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; [Console]::Out.WriteLine("ready screen $($s.Width)x$($s.Height)")
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $w = $line.Split(' ')
  try { switch ($w[0]) {
    'move' { [void][H]::SetCursorPos([int]$w[1], [int]$w[2]); [H]::mouse_event(1, 0, 0, 0, $z) }
    'down' { $held = $w[1]; $f = if ($held -eq 'left') { 2 } else { 8 }; [H]::mouse_event($f, 0, 0, 0, $z) }
    'up' { $f = if ($held -eq 'left') { 4 } else { 16 }; [H]::mouse_event($f, 0, 0, 0, $z) }
    'wheel' { [H]::mouse_event(0x800, 0, 0, 120 * [int]$w[1], $z) }
    'key' { $vk = [int]$w[1]; $f = 0; if ($vk -in 37,38,39,40,46,36,35,33,34,45,91) { $f = 1 }; if ($w[2] -eq 'up') { $f = $f -bor 2 }; [H]::keybd_event($vk, [H]::MapVirtualKey($vk, 0), $f, $z) }
    'shot' { $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height; $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save($w[1], [System.Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $b.Dispose() }
    'place' { $p = Get-Process $w[1] | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1; [void][H]::SetForegroundWindow($p.MainWindowHandle); [void][H]::MoveWindow($p.MainWindowHandle, [int]$w[2], [int]$w[3], [int]$w[4], [int]$w[5], $true) }
  } } catch { [Console]::Error.WriteLine("hid: $_") }
  [Console]::Out.WriteLine('ok')
}
