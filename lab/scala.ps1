# Quanto è ingrandito lo schermo: 0 come consiglia Windows, 1 = 125%, 2 = 150%, come su quasi tutti i portatili.
param([int]$Passi)
Add-Type @'
using System; using System.Runtime.InteropServices;
public class S {
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint a, int b, IntPtr c, uint d);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(long p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  public static bool Metti(int n) { return SystemParametersInfo(0x9F, n, IntPtr.Zero, 1); }
  public static uint Ora() { SetThreadDpiAwarenessContext((IntPtr)(-4)); uint x, y; GetDpiForMonitor(MonitorFromPoint(0, 1), 0, out x, out y); return x; }
}
'@
"messa $([S]::Metti($Passi))"; Start-Sleep 3; "scala $([S]::Ora() / 96)"
