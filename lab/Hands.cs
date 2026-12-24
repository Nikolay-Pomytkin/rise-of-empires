using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Hands {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  delegate bool Each(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Each e, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern uint ExtractIconEx(string f, int i, IntPtr[] a, IntPtr[] b, uint n);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string name; public short spec, driver, size, extra; public int fields, x, y, orient, fixedOut; public short color, duplex, yres, tt, collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string form; public short log; public int bpp, width, height, flags, freq, a, b, c, d, e, f, g, h; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int m, ref DEVMODE v);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettings(ref DEVMODE v, int f);
  public static string Screen(int w, int h) { var v = new DEVMODE(); v.size = (short)Marshal.SizeOf(v); EnumDisplaySettings(null, -1, ref v); int was = v.width * 10000 + v.height;
    v.width = w; v.height = h; v.fields = 0x180000; int r = ChangeDisplaySettings(ref v, 0); Thread.Sleep(700); var n = new DEVMODE(); n.size = (short)Marshal.SizeOf(n); EnumDisplaySettings(null, -1, ref n); return "asked " + w + "x" + h + ": answer " + r + ", now " + n.width + "x" + n.height; }
  public static int Icons(string f) { return (int)ExtractIconEx(f, -1, null, null, 0); }
  static string Text(IntPtr h) { var s = new StringBuilder(2048); GetWindowText(h, s, 2048); return s.ToString(); }
  static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  // Every visible window with its words: "handle|process|class|title|left,top,right,bottom|words inside".
  public static string[] All() { var l = new List<string>(); EnumWindows((h, p) => { if (IsWindowVisible(h)) { uint pid; GetWindowThreadProcessId(h, out pid); RECT r; GetWindowRect(h, out r);
      var inside = new StringBuilder(); if (Class(h) == "#32770") EnumChildWindows(h, (c, q) => { var t = Text(c); if (t != "") inside.Append(t.Replace("\r", "").Replace("\n", " / ")).Append(" // "); return true; }, IntPtr.Zero);
      l.Add(h.ToInt64() + "|" + pid + "|" + Class(h) + "|" + Text(h) + "|" + r.L + "," + r.T + "," + r.R + "," + r.B + "|" + inside); } return true; }, IntPtr.Zero); return l.ToArray(); }
  public static string Client(IntPtr h) { RECT r; GetClientRect(h, out r); var p = new POINT(); ClientToScreen(h, ref p); return r.R + "x" + r.B + " at " + p.X + "," + p.Y; }
  public static void Shot(string file, double scale) { int w = 1, h = 1; var v = new DEVMODE(); v.size = (short)Marshal.SizeOf(v); if (EnumDisplaySettings(null, -1, ref v)) { w = v.width; h = v.height; }
    using (var b = new Bitmap(w, h)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(0, 0, 0, 0, b.Size); var f = file.EndsWith(".png") ? ImageFormat.Png : ImageFormat.Jpeg;
      if (scale == 1) b.Save(file, f); else using (var s = new Bitmap(b, new Size((int)(w * scale), (int)(h * scale)))) s.Save(file, f); } }
  static void At(IntPtr h, int x, int y) { var p = new POINT { X = x, Y = y }; ClientToScreen(h, ref p); SetCursorPos(p.X, p.Y); mouse_event(1, 1, 0, 0, IntPtr.Zero); mouse_event(1, -1, 0, 0, IntPtr.Zero); Thread.Sleep(200); }
  public static void Click(IntPtr h, int x, int y, bool right) { At(h, x, y); mouse_event(right ? 8u : 2u, 0, 0, 0, IntPtr.Zero); Thread.Sleep(90); mouse_event(right ? 16u : 4u, 0, 0, 0, IntPtr.Zero); Thread.Sleep(200); }
  public static void Box(IntPtr h, int x, int y, int a, int b) { At(h, x, y); mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(150); At(h, a, b); mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(200); }
  public static void Wheel(int d) { mouse_event(0x800, 0, 0, d, IntPtr.Zero); Thread.Sleep(150); }
  public static void Key(byte k, int hold) { keybd_event(k, 0, 0, IntPtr.Zero); Thread.Sleep(hold); keybd_event(k, 0, 2, IntPtr.Zero); Thread.Sleep(120); }
  public static void Close(IntPtr h) { PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
  // The start, picture by picture, until `seconds` are over: "milliseconds colours change".
  public static string[] Watch(string folder, string name, double seconds) { var l = new List<string>(); var t = System.Diagnostics.Stopwatch.StartNew(); byte[] last = null; int n = 0;
    while (t.Elapsed.TotalSeconds < seconds) { long ms = t.ElapsedMilliseconds; string f = folder + "\\" + name + "-" + ms.ToString("00000") + ".jpg"; Shot(f, 0.4);
      using (var b = new Bitmap(f)) using (var s = new Bitmap(b, new Size(160, 90))) { var now = new byte[160 * 90 * 3]; var set = new HashSet<int>(); int i = 0; for (int y = 0; y < 90; y++) for (int x = 0; x < 160; x++) { var c = s.GetPixel(x, y); now[i++] = c.R; now[i++] = c.G; now[i++] = c.B; set.Add(c.ToArgb()); }
        double d = 0; if (last != null) { for (i = 0; i < now.Length; i++) d += Math.Abs(now[i] - last[i]); d /= now.Length; } last = now; l.Add(ms + " ms, " + set.Count + " colours, change " + d.ToString("0.0")); }
      n++; int left = (int)(n * 250 - t.ElapsedMilliseconds); if (left > 0) Thread.Sleep(left); } return l.ToArray(); }
}
