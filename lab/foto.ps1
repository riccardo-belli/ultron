# Una schermata, o una ogni mezzo secondo finché c'è il file «film». Uso: foto.ps1 <file.jpg> | foto.ps1 -Film <cartella>
param([string]$File, [string]$Film)
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type 'using System.Runtime.InteropServices; public class D { [DllImport("user32.dll")] public static extern System.IntPtr SetThreadDpiAwarenessContext(System.IntPtr c); }'
[D]::SetThreadDpiAwarenessContext([IntPtr]-4) | Out-Null
function Scatta($dove, $larga) {
    [D]::SetThreadDpiAwarenessContext([IntPtr]-4) | Out-Null
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $p = [System.Windows.Forms.Cursor]::Position
    $g.DrawEllipse([System.Drawing.Pens]::Magenta, $p.X - 6, $p.Y - 6, 12, 12)
    if ($larga) { $j = New-Object System.Drawing.Bitmap $i, $larga, ([int]($b.Height * $larga / $b.Width)); $i.Dispose(); $i = $j }
    $i.Save($dove, [System.Drawing.Imaging.ImageFormat]::Jpeg); $i.Dispose(); $g.Dispose()
}
if ($File) { Scatta $File 0; exit }
$n = 0; while (Test-Path "$Film/film") { try { Scatta ("$Film/{0:d4}-{1}.jpg" -f $n, (Get-Date -Format HHmmss)) 800 } catch {}; $n++; Start-Sleep -Milliseconds 500 }
