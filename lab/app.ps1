# L'app intera sul desktop vero. Claude Code è quello vero, le risposte le dà «cervello.mjs».
param([string]$Nome = 'app', [string]$Passi = 'lab/passi-app.json', [string]$Programma = 'target/x86_64-pc-windows-msvc/debug/ultron.exe', [double]$Minuti = 9, [switch]$Mani, [switch]$Suona)
$ErrorActionPreference = 'Continue'
$qui = (Get-Location).Path; $e = "$qui/esiti/$Nome"
New-Item -ItemType Directory $e, "$e/film" -Force | Out-Null
if (-not (Get-Command claude -ErrorAction SilentlyContinue)) { npm i -g '@anthropic-ai/claude-code' *> "$e/npm.txt" }
claude --version *>> "$e/npm.txt"
$env:ANTHROPIC_BASE_URL = 'http://127.0.0.1:8787'; $env:CLAUDE_CODE_OAUTH_TOKEN = 'prova'; $env:CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC = '1'
$cervello = Start-Process node -ArgumentList "lab/cervello.mjs 8787 `"$e/cervello.txt`" `"$qui/lab/copione.mjs`"" -NoNewWindow -PassThru -RedirectStandardError "$e/cervello.err.txt"
New-Item "$e/film/film" -ItemType File -Force | Out-Null
$film = Start-Process powershell -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File lab/foto.ps1 -Film `"$e/film`"" -WindowStyle Hidden -PassThru
$env:ULTRON_MUTO = '1'; $env:ULTRON_SENZA_POSTA = '1'; $env:ULTRON_SI_VEDE = '1'
$env:ULTRON_PROVA = (Resolve-Path $Passi).Path; $env:ULTRON_PROVA_ESITI = "$e/esiti.jsonl"
if ($Mani) { $env:ULTRON_PROVA_RESTA = '1' }
if ($Suona) {
    # Con le casse: la voce passa da un server locale, esce davvero e viene registrata.
    Remove-Item env:ULTRON_MUTO
    $env:FISH_AUDIO_API_KEY = 'chiave-di-prova-0123456789'; $env:ULTRON_FISH_DI_PROVA = 'http://127.0.0.1:8788/v1/tts'
    $fish = Start-Process node -ArgumentList "lab/fish.mjs 8788 `"$e/fish.txt`" `"$qui/lab/voci`"" -NoNewWindow -PassThru
    $reg = Start-Process 'target/x86_64-pc-windows-msvc/debug/examples/registra.exe' -ArgumentList "`"$e/casse.wav`"" -NoNewWindow -PassThru -RedirectStandardOutput "$e/registra.txt" -RedirectStandardError "$e/registra.err.txt"
    Start-Sleep 1
}
$env:RUST_LOG = 'info,hyper=warn,reqwest=warn,tao=warn,wry=warn'
$u = Start-Process $Programma -NoNewWindow -PassThru -RedirectStandardOutput "$e/ultron.txt" -RedirectStandardError "$e/ultron.err.txt"; $null = $u.Handle
if ($Mani) {
    $env:ULTRON_PROVA_RESTA = $null
    for ($i = 0; $i -lt 60 -and -not ((Get-Content "$e/esiti.jsonl" -ErrorAction SilentlyContinue) -match '"fine"'); $i++) { Start-Sleep 1 }
    $m = Start-Process powershell -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File lab/mani.ps1 -Dove `"$e`"" -NoNewWindow -PassThru -RedirectStandardError "$e/mani.err.txt" -RedirectStandardOutput "$e/mani.out.txt"; $null = $m.Handle
    if (-not $m.WaitForExit(150000)) { $m.Kill() }
    $Minuti = 0.2
}
$da = Get-Date
if (-not $u.WaitForExit([int]($Minuti * 60000))) { "$Nome FERMATO" | Tee-Object -Append esiti/passi.txt; taskkill /T /F /PID $u.Id | Out-Null }
else { "$Nome uscita $($u.ExitCode) in $([int]((Get-Date) - $da).TotalSeconds) s" | Tee-Object -Append esiti/passi.txt }
Start-Sleep 1
"rimasti: " + ((Get-Process ultron, claude, hover* -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name) $($_.Id)" }) -join ', ') | Tee-Object -Append esiti/passi.txt
if ($Suona) { New-Item "$e/casse.wav.basta" -ItemType File | Out-Null; $reg.WaitForExit(15000) | Out-Null; Stop-Process $fish.Id -Force; Remove-Item env:FISH_AUDIO_API_KEY, env:ULTRON_FISH_DI_PROVA; Get-Content "$e/registra.txt", "$e/registra.err.txt" }
Remove-Item "$e/film/film"; Stop-Process $cervello.Id -Force; Start-Sleep 1
Get-Content "$env:LOCALAPPDATA/Ultron/actions.jsonl" -Tail 80 -ErrorAction SilentlyContinue | Out-File "$e/azioni.txt" -Encoding utf8
Get-Content "$e/esiti.jsonl" -ErrorAction SilentlyContinue
