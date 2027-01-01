# Accende Ultron. Lo chiamano «Avvia Ultron.cmd» e «Avvia per il video.cmd».
param([switch]$Video)
$ErrorActionPreference = 'Stop'
$radice = Split-Path -Parent $PSScriptRoot
$app = "$radice\target\release\ultron.exe"
$dati = "$env:LOCALAPPDATA\Ultron"
$registro = "$dati\ultron.log"
$utf8 = New-Object Text.UTF8Encoding $false

# Ultron acceso tiene chiuso questo file.
function Acceso {
  if (-not [IO.File]::Exists("$dati\aperto")) { return $false }
  $file = [IO.File]::Open("$dati\aperto", 'Open', 'Read', 'ReadWrite, Delete')
  try { $file.Lock(0, 1); $file.Unlock(0, 1); return $false } catch [IO.IOException] { return $true } finally { $file.Dispose() }
}

# Chi ha fatto doppio clic deve avere il tempo di leggere. La pagina della voce non aspetta.
function Saluta($testo) {
  Write-Host $testo
  if (-not [Console]::IsInputRedirected) { Start-Sleep -Seconds 4 }
}

if (-not [IO.File]::Exists($app)) {
  Write-Host 'Manca la versione compilata. Fai prima doppio clic su «Installa Ultron.cmd».'
  exit 1
}
[void][IO.Directory]::CreateDirectory($dati)
if (Acceso) {
  if ($Video) {
    Write-Host 'Ultron è già acceso, con le tue note e la tua posta. Apri il centro di controllo, premi Esci e rilancia questo file.'
    exit 1
  }
  Saluta 'Ultron è già acceso: sta in alto, al centro dello schermo. Premi \ due volte e parla.'
  exit 0
}

$env:HF_HUB_DISABLE_TELEMETRY = '1'
$env:DO_NOT_TRACK = '1'
# Le impostazioni stanno in .env e vincono su quelle che c'erano già. «Avvia per il video» fissa le sue.
$nomi = 'FISH_AUDIO_API_KEY', 'GEMINI_API_KEY', 'ULTRON_NOTE', 'ULTRON_POSTA', 'ULTRON_CALENDARIO', 'ULTRON_SENZA_POSTA', 'ULTRON_CHIEDE', 'ULTRON_RIFLESSI'
$delVideo = 'ULTRON_NOTE', 'ULTRON_SENZA_POSTA'
if ([IO.File]::Exists("$radice\.env")) {
  foreach ($riga in [IO.File]::ReadAllLines("$radice\.env")) {
    if ($riga -cnotmatch '^([A-Z_]+)=(.*)$') { continue }
    $nome = $matches[1]
    # Spazi in coda e virgolette intorno non fanno parte del valore.
    $valore = $matches[2].Trim() -replace '^"(.*)"$', '$1' -replace "^'(.*)'$", '$1'
    if ($valore -and $nomi -ccontains $nome -and -not ($Video -and $delVideo -ccontains $nome)) {
      [Environment]::SetEnvironmentVariable($nome, $valore, 'Process')
    }
  }
}
$avvio = 'Avvia Ultron.cmd'
if ($Video) {
  $avvio = 'Avvia per il video.cmd'
  $env:ULTRON_NOTE = "$radice\examples\note-video"
  $env:ULTRON_SENZA_POSTA = '1'
  $env:ULTRON_RICORDI = "$dati\ricordi-video.json"
  # Di solito la capsula non entra nelle registrazioni dello schermo.
  $env:ULTRON_SI_VEDE = '1'
}
if ($env:ULTRON_NOTE -match '^~[\\/]') { $env:ULTRON_NOTE = $env:USERPROFILE + $env:ULTRON_NOTE.Substring(1) }
if ('0', 'no', 'false', 'off' -contains $env:ULTRON_SENZA_POSTA) { $env:ULTRON_SENZA_POSTA = $null }
# La voce scelta nella pagina «Scegli la voce». Senza, vale quella scritta nell'app.
if (-not $env:ULTRON_VOCE -and [IO.File]::Exists("$dati\voce-scelta")) {
  # La voce e poi il modello. Nel nome di una voce ci possono essere spazi: il modello è l'ultima parola.
  $scelta = [IO.File]::ReadAllText("$dati\voce-scelta").Trim()
  $taglio = $scelta.LastIndexOf(' ')
  if ($taglio -gt 0) {
    $env:ULTRON_VOCE = $scelta.Substring(0, $taglio)
    $env:ULTRON_VOCE_MODELLO = $scelta.Substring($taglio + 1)
  }
}
# La pagina della voce riaccende Ultron nello stesso modo.
[IO.File]::WriteAllText("$dati\avvio", "$avvio`n", $utf8)
if (-not $env:FISH_AUDIO_API_KEY) {
  [void](Start-Process -FilePath $app -ArgumentList '--prepara' -WorkingDirectory $radice -PassThru)
  Saluta 'Manca la chiave di Fish Audio, senza cui Ultron non parla. Si mette nella finestra che si apre adesso.'
  exit 0
}

# Il registro lo scrive Ultron da sé: così non resta legato a questa finestra.
$ultron = Start-Process -FilePath $app -WorkingDirectory $radice -PassThru
if ($ultron.WaitForExit(2500)) {
  Write-Host 'Ultron non è partito.'
  if ([IO.File]::Exists($registro)) {
    Write-Host 'Il motivo è qui:'
    Get-Content -LiteralPath $registro -Tail 5 -Encoding UTF8 | Write-Host
  }
  exit 1
}
Saluta 'Ultron è acceso: sta in alto, al centro dello schermo. Premi \ due volte e parla.'
exit 0
