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
Get-Process msedge, chrome, firefox, mspaint, notepad -ErrorAction SilentlyContinue | Stop-Process -Force
# Su ARM ogni tanto compare da sola la finestra che chiede di aggiornare WSL e copre le altre.
$guardia = Start-Process pwsh -ArgumentList '-NoProfile -Command "while ($true) { Get-Process wsl -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 400 }"' -WindowStyle Hidden -PassThru
function Passo($nome, $minuti, $file, $argomenti) {
    $da = Get-Date
    $p = Start-Process -FilePath $file -ArgumentList $argomenti -NoNewWindow -PassThru -RedirectStandardOutput "esiti/$nome.txt" -RedirectStandardError "esiti/$nome.err.txt"
    $null = $p.Handle
    if (-not $p.WaitForExit($minuti * 60000)) { taskkill /T /F /PID $p.Id | Out-Null; "$nome FERMATO dopo $minuti minuti" | Tee-Object -Append esiti/passi.txt }
    else { "$nome uscita $($p.ExitCode) in $([int]((Get-Date) - $da).TotalSeconds) s" | Tee-Object -Append esiti/passi.txt }
    Get-Content "esiti/$nome.txt" -Tail 40
}
$env:ANTHROPIC_BASE_URL = 'http://127.0.0.1:8787'; $env:CLAUDE_CODE_OAUTH_TOKEN = 'prova'; $env:CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC = '1'
# Senza Claude Code l'installatore deve dirlo e fermarsi prima di compilare.
$intero = $env:Path; $env:Path = (($env:Path -split ';') | Where-Object { $_ -and -not (Test-Path "$_\claude.cmd") -and -not (Test-Path "$_\claude.exe") }) -join ';'
Passo 'installa-manca' 5 'cmd' '/c call "Installa Ultron.cmd" <nul'
$env:Path = $intero
if (-not (Get-Command claude -ErrorAction SilentlyContinue)) { npm i -g '@anthropic-ai/claude-code' *> esiti/npm.txt }
Passo 'installa' 60 'cmd' '/c call "Installa Ultron.cmd" <nul'
Get-ChildItem "$env:LOCALAPPDATA/Ultron/voce" | Format-Table Name, Length | Out-File esiti/voce.txt
icacls .env | Out-File -Append esiti/voce.txt
$u = 'target/release/ultron.exe'
function Pulisci { Get-Process msedge, chrome, firefox, mspaint, notepad, CalculatorApp, win32calc, ultron -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
./lab/app.ps1 -Nome app -Programma $u
Pulisci
./lab/app.ps1 -Nome voce -Passi lab/passi-voce.json -Programma $u
Pulisci
./lab/app.ps1 -Nome mani -Passi lab/passi-mani.json -Programma $u -Mani
Pulisci
# Le note: una cartella con spazi e accenti, con dentro quello che non si deve aprire.
$note = "$env:USERPROFILE\Documents\Le note, è una prova"
New-Item -ItemType Directory "$note\riservato" -Force | Out-Null; Copy-Item examples\note-video\* $note -Recurse -Force
'PAROLA-SEGRETA' | Out-File "$note\riservato\compensi.md" -Encoding utf8; 'PAROLA-SEGRETA=1' | Out-File "$note\.env" -Encoding ascii
$env:ULTRON_NOTE = $note
./lab/app.ps1 -Nome note -Passi lab/passi-note.json -Programma $u
Remove-Item env:ULTRON_NOTE
Pulisci
if ($env:PROCESSOR_ARCHITECTURE -eq 'AMD64') {
    Passo 'blender' 12 'pwsh' '-NoProfile -File lab/blender.ps1'
    ./lab/app.ps1 -Nome scena -Passi lab/passi-blender.json -Programma $u -Minuti 5
    Copy-Item "$env:LOCALAPPDATA/Ultron/blender/*.json" esiti/scena -ErrorAction SilentlyContinue
    Get-Process blender -ErrorAction SilentlyContinue | Stop-Process -Force
    Pulisci
}
Passo 'casse' 4 'pwsh' '-NoProfile -File lab/casse.ps1'
Passo 'compila-registra' 20 'cargo' "build --target $t -p buadive-voice --example registra"
./lab/app.ps1 -Nome audio -Passi lab/passi-audio.json -Programma $u -Suona
Pulisci
Remove-Item env:ULTRON_PROVA, env:ULTRON_PROVA_ESITI, env:ULTRON_PROVA_RESTA, env:ULTRON_SI_VEDE, env:ULTRON_MUTO, env:ULTRON_SENZA_POSTA -ErrorAction SilentlyContinue
$cervello = Start-Process node -ArgumentList "lab/cervello.mjs 8787 `"$((Get-Location).Path)/esiti/avvio-cervello.txt`" `"$((Get-Location).Path)/lab/copione.mjs`"" -WindowStyle Hidden -PassThru
Passo 'avvia' 2 'cmd' '/c call "Avvia Ultron.cmd" <nul'
Passo 'avvia-due' 2 'cmd' '/c call "Avvia Ultron.cmd" <nul'
Start-Sleep 5
Passo 'voci' 4 'powershell' '-NoProfile -ExecutionPolicy Bypass -File lab/voci.ps1'
Pulisci
Passo 'avvia-video' 2 'cmd' '/c call "Avvia per il video.cmd" <nul'
Start-Sleep 4
powershell -NoProfile -ExecutionPolicy Bypass -File lab/foto.ps1 esiti/avvia-video.jpg
Copy-Item "$env:LOCALAPPDATA/Ultron/ultron.log", "$env:LOCALAPPDATA/Ultron/voce-scelta" esiti -ErrorAction SilentlyContinue
Stop-Process $cervello.Id -Force
Pulisci
Passo 'compila' 40 'cargo' "build --target $t -p reflexdesk --example windows_desktop"
Passo 'schermo' 9 "target/$t/debug/examples/windows_desktop.exe" 'esiti/schermo'
Pulisci
# Di nuovo, con lo schermo ingrandito.
powershell -NoProfile -ExecutionPolicy Bypass -File lab/scala.ps1 2 | Tee-Object esiti/scala.txt
./lab/app.ps1 -Nome app150 -Programma $u
Pulisci
./lab/app.ps1 -Nome mani150 -Passi lab/passi-mani.json -Programma $u -Mani
Pulisci
Remove-Item env:ULTRON_PROVA, env:ULTRON_PROVA_ESITI, env:ULTRON_PROVA_RESTA, env:ULTRON_SI_VEDE, env:ULTRON_MUTO, env:ULTRON_SENZA_POSTA -ErrorAction SilentlyContinue
Passo 'schermo150' 9 "target/$t/debug/examples/windows_desktop.exe" 'esiti/schermo150'
Pulisci
powershell -NoProfile -ExecutionPolicy Bypass -File lab/scala.ps1 0 | Tee-Object -Append esiti/scala.txt
Passo 'prove' 40 'cargo' "test --target $t --workspace --no-fail-fast"
rustup component add clippy *> esiti/clippy-metti.txt
Passo 'clippy' 25 'cargo' "clippy --target $t --workspace --all-targets"
Stop-Process $guardia.Id -Force -ErrorAction SilentlyContinue
