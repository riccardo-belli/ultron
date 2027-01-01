# Come farebbe una persona: tastiera e mouse dal di fuori, con Ultron acceso. I tasti portano il segno delle prove.
param([string]$Dove)
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Threading;
public class M {
  [StructLayout(LayoutKind.Sequential)] struct KI { public ushort vk, scan; public uint flags, time; public IntPtr extra; public uint a, b; }
  [StructLayout(LayoutKind.Sequential)] struct MI { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] struct U { [FieldOffset(0)] public KI k; [FieldOffset(0)] public MI m; }
  [StructLayout(LayoutKind.Sequential)] struct IN { public uint type; public U u; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, IN[] i, int size);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(long p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  public static double Scala() { SetThreadDpiAwarenessContext((IntPtr)(-4)); uint x, y; GetDpiForMonitor(MonitorFromPoint(0, 1), 0, out x, out y); return x / 96.0; }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadKeyboardLayout(string id, uint f);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint t);
  static void Invia(IN i) { SendInput(1, new[] { i }, Marshal.SizeOf(typeof(IN))); }
  public static void Scan(ushort scan) { foreach (uint f in new uint[] { 8, 8 | 2 }) { var i = new IN { type = 1 }; i.u.k = new KI { scan = scan, flags = f, extra = (IntPtr)0x554c54 }; Invia(i); Thread.Sleep(40); } }
  public static void Vk(ushort vk) { foreach (uint f in new uint[] { 0, 2 }) { var i = new IN { type = 1 }; i.u.k = new KI { vk = vk, flags = f }; Invia(i); Thread.Sleep(25); } }
  public static void Scrivi(string s) { foreach (char c in s) foreach (uint f in new uint[] { 4, 4 | 2 }) { var i = new IN { type = 1 }; i.u.k = new KI { scan = c, flags = f }; Invia(i); Thread.Sleep(12); } }
  public static void Vai(int x, int y) { var p = System.Windows.Forms.Cursor.Position; for (int k = 1; k <= 12; k++) { SetCursorPos(p.X + (x - p.X) * k / 12, p.Y + (y - p.Y) * k / 12); Thread.Sleep(15); } }
  public static void Clic() { foreach (uint f in new uint[] { 2, 4 }) { var i = new IN { type = 0 }; i.u.m = new MI { flags = f }; Invia(i); Thread.Sleep(50); } }
  public static string Davanti() { var h = GetForegroundWindow(); var t = new StringBuilder(200); var c = new StringBuilder(200); GetWindowText(h, t, 200); GetClassName(h, c, 200); uint p; GetWindowThreadProcessId(h, out p); return p + " " + c + " «" + t + "»"; }
  public static string Lingua(string id) { var l = LoadKeyboardLayout(id, 1); var h = GetForegroundWindow(); PostMessage(h, 0x50, IntPtr.Zero, l); Thread.Sleep(600); uint p; return GetKeyboardLayout(GetWindowThreadProcessId(h, out p)).ToInt64().ToString("x"); }
}
'@ -ReferencedAssemblies System.Windows.Forms, System.Drawing
$scala = [M]::Scala()
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$s = [System.Windows.Forms.SystemInformation]::PrimaryMonitorSize; $cx = [int]($s.Width / 2)
$n = 0
function Foto($nome) {
    $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height; $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
    $script:n++; $b.Save(("$Dove/mani-{0:d2}-$nome.jpg" -f $script:n), [System.Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $b.Dispose()
}
function Dico($cosa, $valore) { "$cosa : $valore" | Tee-Object -Append "$Dove/mani.txt" }
function Testo {
    $e = [System.Windows.Automation.AutomationElement]::FocusedElement
    try { $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch { try { $e.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern).DocumentRange.GetText(500) } catch { "?" + $e.Current.Name } }
}
Dico 'schermo' "$($s.Width)x$($s.Height) scala $scala"
[M]::Vai(300, [int]($s.Height * 0.6)); Start-Sleep 6
Dico 'davanti a riposo' ([M]::Davanti()); Foto 'riposo'
foreach ($l in @('00000410', 0x29), @('00000409', 0x2b)) {
    Dico "tastiera $($l[0])" ([M]::Lingua($l[0]))
    $prima = Testo
    [M]::Scan($l[1]); Start-Sleep -Milliseconds 900
    Dico 'un \ solo' "prima «$prima» dopo «$(Testo)»"
    [M]::Scan(0x1e); [M]::Scan($l[1]); [M]::Scan(0x30); Start-Sleep -Milliseconds 300
    Dico 'a\b scritto in fretta' "«$(Testo)»"
    $prima = Testo
    [M]::Scan($l[1]); Start-Sleep -Milliseconds 120; [M]::Scan($l[1]); Start-Sleep -Milliseconds 700
    Dico 'doppio \' "testo cambiato: $((Testo) -ne $prima), davanti $([M]::Davanti())"; Foto "doppio-$($l[0])"
    [M]::Scan($l[1]); Start-Sleep -Milliseconds 120; [M]::Scan($l[1]); Start-Sleep 6
}
[M]::Vai($cx, 3); Start-Sleep -Milliseconds 900; Foto 'sopra'
Dico 'davanti col mouse in alto' ([M]::Davanti())
[M]::Vai([int]($cx + 176 * $scala), [int](32 * $scala)); Start-Sleep -Milliseconds 300; [M]::Clic(); Start-Sleep -Milliseconds 900; Foto 'centro'
[M]::Clic(); Start-Sleep -Milliseconds 500
[M]::Vai($cx, [int](32 * $scala)); Start-Sleep -Milliseconds 200; [M]::Clic(); Start-Sleep -Milliseconds 500
Dico 'davanti dopo il clic nel campo' ([M]::Davanti())
[M]::Scrivi('che ore sono'); Start-Sleep -Milliseconds 400; Foto 'scritto'; [M]::Vk(0x0d); Start-Sleep -Milliseconds 900; Foto 'risposta'
[M]::Vai(300, [int]($s.Height * 0.6)); Start-Sleep 1
Dico 'davanti dopo la risposta' ([M]::Davanti())
Start-Sleep 6
# Un clic appena fuori dalla capsula deve arrivare all'app che c'è sotto.
[M]::Vai([int]($cx - 260 * $scala), [int](60 * $scala)); [M]::Clic(); Start-Sleep -Milliseconds 400; Dico 'davanti dopo un clic di fianco alla capsula' ([M]::Davanti())
[M]::Vai($cx, 3); Start-Sleep -Milliseconds 900; [M]::Vai([int]($cx + 176 * $scala), [int](32 * $scala)); Start-Sleep -Milliseconds 300; [M]::Clic(); Start-Sleep -Milliseconds 900
# «Esci» sta in fondo a destra nel centro di controllo: lo si cerca per nome.
$e = [System.Windows.Automation.AutomationElement]::RootElement.FindFirst('Descendants', (New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::NameProperty), 'Esci'))
if ($e) { $r = $e.Current.BoundingRectangle; Dico 'Esci' "$r"; [M]::Vai([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); Start-Sleep -Milliseconds 300; Foto 'esci'; [M]::Clic(); Start-Sleep 4 } else { Dico 'Esci' 'non trovato'; Foto 'esci-manca' }
Dico 'rimasti dopo Esci' ((Get-Process ultron, claude -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name) $($_.Id)" }) -join ', ')
Foto 'dopo'
