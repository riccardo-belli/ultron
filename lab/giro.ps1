$ErrorActionPreference = 'Continue'
$env:CARGO_TERM_COLOR = 'never'
Remove-Item -Recurse -Force esiti -ErrorAction SilentlyContinue
New-Item -ItemType Directory esiti | Out-Null
$t = 'x86_64-pc-windows-msvc'
git log --oneline -1 | Out-File esiti/commit.txt
./lab/prepara.ps1 *> esiti/prepara.txt
# Windows 11 si apre sulla schermata della privacy, che copre tutto.
Get-Process | Where-Object MainWindowTitle | Format-Table Id, Name, MainWindowTitle -AutoSize | Out-File esiti/finestre.txt
Get-Process WWAHost, CloudExperienceHostBroker, UserOOBEBroker, wsl -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process msedge, chrome, firefox, mspaint -ErrorAction SilentlyContinue | Stop-Process -Force
function Passo($nome, $minuti, $file, $argomenti) {
    $da = Get-Date
    $p = Start-Process -FilePath $file -ArgumentList $argomenti -NoNewWindow -PassThru -RedirectStandardOutput "esiti/$nome.txt" -RedirectStandardError "esiti/$nome.err.txt"
    $null = $p.Handle
    if (-not $p.WaitForExit($minuti * 60000)) { taskkill /T /F /PID $p.Id | Out-Null; "$nome FERMATO dopo $minuti minuti" | Tee-Object -Append esiti/passi.txt }
    else { "$nome uscita $($p.ExitCode) in $([int]((Get-Date) - $da).TotalSeconds) s" | Tee-Object -Append esiti/passi.txt }
    Get-Content "esiti/$nome.txt" -Tail 40
}
Passo 'compila' 40 'cargo' "build --target $t -p reflexdesk --example windows_desktop"
Passo 'schermo' 9 "target/$t/debug/examples/windows_desktop.exe" 'esiti/schermo'
Get-Process msedge, chrome, firefox, mspaint, notepad, CalculatorApp, win32calc -ErrorAction SilentlyContinue | Stop-Process -Force
Passo 'compila-app' 40 'cargo' "build --target $t -p ultron"
./lab/app.ps1
Passo 'prove-voce' 25 'cargo' "test --target $t -p buadive-core -p buadive-providers -p buadive-voice --no-fail-fast"
Passo 'prove-app' 25 'cargo' "test --target $t -p ultron --no-fail-fast"
