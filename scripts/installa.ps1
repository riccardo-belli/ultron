# Prepara Ultron da zero: controlla che cosa manca, scarica il modello che capisce la voce, crea «.env» e compila.
# Si può rilanciare quando vuoi: quello che c'è già non si scarica due volte e le chiavi che hai scritto restano.
$ErrorActionPreference = 'Stop'
$radice = Split-Path -Parent $PSScriptRoot
$voce = "$env:LOCALAPPDATA\Ultron\voce"
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$chiede = [Environment]::UserInteractive -and -not [Console]::IsInputRedirected
$manca = $false
$chiuso = $null

function Bene($testo) { Write-Host "[ok]    $testo" }
function Manca($testo, $come) {
  Write-Host "[manca] $testo" -ForegroundColor Red
  foreach ($riga in $come) { Write-Host "        $riga" }
  $script:manca = $true
}
function Nota($testo) { foreach ($riga in $testo) { Write-Host "[nota]  $riga" -ForegroundColor Yellow } }
function Basta($testo) { Write-Host "[fermo] $testo" -ForegroundColor Red; exit 1 }
function Valore($chiave, $nome) { (Get-ItemProperty -LiteralPath $chiave -ErrorAction SilentlyContinue).$nome }

# I programmi di altri scrivono gli avanzamenti dove PowerShell si aspetta gli errori. Conta il codice di uscita.
function Fuori($comando) {
  $ErrorActionPreference = 'Continue'
  & $comando
}

# Come Ultron: prima un programma vero, poi il comando di npm. Il «claude» di WindowsApps è l'app di chat.
function TrovaClaude {
  $cartelle = @($env:Path -split ';') + @(
    "$env:USERPROFILE\.local\bin", "$env:LOCALAPPDATA\Microsoft\WinGet\Links", "$env:LOCALAPPDATA\Programs\claude", "$env:LOCALAPPDATA\Programs\ClaudeCode",
    "$env:APPDATA\npm", "$env:ProgramFiles\nodejs", "$env:ProgramFiles\WinGet\Links", "$env:LOCALAPPDATA\Programs\nodejs", "$env:LOCALAPPDATA\Volta\bin",
    "$env:LOCALAPPDATA\pnpm", $env:NVM_SYMLINK, "$env:USERPROFILE\.bun\bin", "$env:USERPROFILE\scoop\shims")
  $cartelle = $cartelle | Where-Object { $_ } | ForEach-Object { $_.Trim('"').TrimEnd('\') } | Where-Object { $_ -and $_ -notlike '*\WindowsApps' }
  foreach ($cartella in $cartelle) { if ([IO.File]::Exists("$cartella\claude.exe")) { return "$cartella\claude.exe" } }
  foreach ($cartella in $cartelle) {
    $comando = "$cartella\claude.cmd"
    if (-not [IO.File]::Exists($comando)) { continue }
    # Il comando di npm dice quale programma fa partire, e Ultron parte da quello.
    foreach ($trovato in [regex]::Matches([IO.File]::ReadAllText($comando), '"%(?:~dp0|dp0%)\\?([^"]+\.(?:exe|js|cjs|mjs))"')) {
      $dentro = $trovato.Groups[1].Value
      if ($dentro -notmatch '^node\.exe$' -and [IO.File]::Exists("$cartella\$dentro")) { return $comando }
    }
    $script:chiuso = $comando
  }
}

Write-Host "Controllo che cosa c'è`n"

$versione = [int](Valore 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' 'CurrentBuildNumber')
$quale = if ($versione -ge 22000) { 'Windows 11' } else { 'Windows 10' }
if ($versione -ge 19041) { Bene "$quale ($versione)" } else { Manca "Serve Windows 11, oppure Windows 10 dalla versione 2004. Qui c'è la $versione" 'Si aggiorna da Impostazioni, Windows Update.' }

$chip = Valore 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment' 'PROCESSOR_ARCHITECTURE'
if ($chip -eq 'AMD64') { Bene 'Processore a 64 bit' }
elseif ($chip -eq 'ARM64' -and $versione -ge 22000) { Bene 'Processore ARM: uso il programma x64, che Windows 11 fa girare in emulazione. È più lento a capire la voce.' }
else { Manca "Il processore è $chip" 'Serve un PC a 64 bit. Su ARM serve Windows 11.' }

# Il collegatore di Microsoft e le librerie di Windows: senza, Rust non può chiudere il programma.
$programmi = ${env:ProgramFiles(x86)}
$vswhere = "$programmi\Microsoft Visual Studio\Installer\vswhere.exe"
$strumenti = if ([IO.File]::Exists($vswhere)) { Fuori { & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath } }
$kit = Valore 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots' 'KitsRoot10'
if (-not $kit) { $kit = "$programmi\Windows Kits\10\" }
$librerie = Get-ChildItem -Path "${kit}Lib\*\um\x64\kernel32.lib" -ErrorAction SilentlyContinue
if ($strumenti -and $librerie) { Bene 'Strumenti C++ di Microsoft' }
else {
  Manca 'Mancano gli strumenti C++ di Microsoft (Visual Studio Build Tools)' @(
    'Si scaricano da https://visualstudio.microsoft.com/visual-cpp-build-tools/'
    'Nella finestra che si apre scegli «Sviluppo di applicazioni desktop con C++» e premi Installa.'
    'Occupano circa 7 GB. La licenza di Microsoft la leggi e la accetti tu.')
}

if (Get-Command rustup.exe -CommandType Application -ErrorAction SilentlyContinue) { Bene 'Rust' }
else { Manca 'Manca Rust' 'Si installa da https://rustup.rs: scarica rustup-init.exe e premi Invio alla scelta proposta.' }

# Le librerie della voce sono fatte con la 14.44: con una più vecchia possono chiudersi da sole.
$sistema = "$env:SystemRoot\System32"
$assenti = 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll' | Where-Object { -not [IO.File]::Exists("$sistema\$_") }
$runtime = if (-not $assenti) { [Diagnostics.FileVersionInfo]::GetVersionInfo("$sistema\msvcp140.dll") }
if ($runtime -and ($runtime.FileMajorPart -gt 14 -or ($runtime.FileMajorPart -eq 14 -and $runtime.FileMinorPart -ge 44))) { Bene 'Visual C++ Redistributable' }
else {
  $come = 'Si scarica da https://aka.ms/vc14/vc_redist.x64.exe'
  if ($runtime) { Manca "Il Visual C++ Redistributable è vecchio ($($runtime.FileMajorPart).$($runtime.FileMinorPart)), serve dalla 14.44" $come }
  else { Manca 'Manca il Visual C++ Redistributable x64' $come }
}

$motore = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$web = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients', 'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients', 'HKCU:\Software\Microsoft\EdgeUpdate\Clients' |
  ForEach-Object { Valore "$_\$motore" 'pv' } | Where-Object { $_ -and $_ -ne '0.0.0.0' }
if ($web) { Bene 'WebView2' } else { Manca 'Manca WebView2, che disegna la capsula' 'Si scarica da https://developer.microsoft.com/microsoft-edge/webview2/ (Evergreen Bootstrapper).' }

$claude = TrovaClaude
if ($claude) {
  # Ultron usa l'accesso di Claude Code, mai una chiave lasciata nell'ambiente.
  $env:ANTHROPIC_API_KEY = $null
  $env:ANTHROPIC_AUTH_TOKEN = $null
  Fuori { & $claude auth status *> $null }
  if ($LASTEXITCODE -eq 0) { Bene "Claude Code, con l'accesso fatto" } else { Manca "Claude Code c'è ma non hai fatto l'accesso" 'Si fa con: claude auth login' }
}
elseif ($chiuso) { Manca "Claude Code c'è, ma passa da $chiuso e da lì Ultron non può usarlo" 'Installalo come dice https://code.claude.com/docs/en/quickstart: può stare accanto a quello che hai. Poi: claude auth login' }
else { Manca 'Manca Claude Code' 'Si installa da https://code.claude.com/docs/en/quickstart, poi: claude auth login' }

$curl = "$sistema\curl.exe"
if (-not [IO.File]::Exists($curl)) { Manca 'Manca curl.exe, che fa parte di Windows' 'Torna con gli aggiornamenti di Windows Update.' }

if ((Valore 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy' 'VerifiedAndReputablePolicyState') -eq 1) {
  Nota 'Controllo intelligente delle app è acceso: può bloccare i programmi compilati sul tuo PC, che non hanno una firma.', 'Se la compilazione si ferma o Ultron non parte, il motivo può essere questo.'
}
if ($env:OneDrive -and "$radice\".StartsWith("$($env:OneDrive.TrimEnd('\'))\", [StringComparison]::OrdinalIgnoreCase)) {
  Nota 'Questa cartella sta dentro OneDrive, che proverebbe a caricare anche i 4 GB della compilazione.', "Conviene spostarla, per esempio in $env:USERPROFILE\ultron, e rilanciare da lì."
}

if ($manca) { Write-Host "`nSistema le voci con [manca] e rilancia «Installa Ultron.cmd»."; exit 1 }

function Impronta($file) {
  $flusso = [IO.File]::OpenRead($file)
  try { [BitConverter]::ToString((New-Object Security.Cryptography.SHA256CryptoServiceProvider).ComputeHash($flusso)).Replace('-', '').ToLowerInvariant() } finally { $flusso.Dispose() }
}

# nome, impronta sha256, indirizzo. Un file con un'impronta diversa si butta.
function Prendi($nome, $impronta, $indirizzo) {
  $file = "$voce\$nome"
  $parte = "$file.parte"
  if ([IO.File]::Exists($file) -and (Impronta $file) -eq $impronta) { return }
  # Una copia intera rimasta a metà strada non si riscarica.
  if (-not [IO.File]::Exists($parte) -or (Impronta $parte) -ne $impronta) {
    Write-Host "Scarico $nome"
    Fuori { & $curl -fL --retry 3 -C - --progress-bar -o $parte $indirizzo }
    if ($LASTEXITCODE -ne 0) { Basta "Lo scaricamento di $nome si è fermato. Rilancia «Installa Ultron.cmd»: riparte da dove era arrivato." }
  }
  if ((Impronta $parte) -ne $impronta) {
    Remove-Item -LiteralPath $parte -Force
    Basta "$nome non è quello giusto: l'impronta non torna. L'ho buttato: rilancia «Installa Ultron.cmd»."
  }
  Move-Item -LiteralPath $parte -Destination $file -Force
}

# Toglie da un pacchetto Python solo le librerie.
function Estrai($pacchetto, $nomi) {
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $zip = [IO.Compression.ZipFile]::OpenRead("$voce\$pacchetto")
  try {
    foreach ($nome in $nomi) {
      $dentro = $zip.Entries | Where-Object { $_.Name -eq $nome } | Select-Object -First 1
      if (-not $dentro) { Basta "In $pacchetto non trovo $nome" }
      [IO.Compression.ZipFileExtensions]::ExtractToFile($dentro, "$voce\$nome.parte", $true)
      Move-Item -LiteralPath "$voce\$nome.parte" -Destination "$voce\$nome" -Force
    }
  }
  finally { $zip.Dispose() }
  Remove-Item -LiteralPath "$voce\$pacchetto" -Force
}
function Mancano($nomi) { @($nomi | Where-Object { -not [IO.File]::Exists("$voce\$_") }).Count -gt 0 }

Write-Host "`nPreparo il riconoscimento della voce (circa 1,4 GB, solo la prima volta)`n"
[void][IO.Directory]::CreateDirectory($voce)
Prendi 'cohere-transcribe-2.0-Q4_K_M.gguf' '27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890' `
  'https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q4_K_M.gguf'
Prendi 'silero_vad.onnx' 'f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31' `
  'https://raw.githubusercontent.com/snakers4/silero-vad/v6.3/src/silero_vad/data/silero_vad.onnx'
# Una libreria per ogni famiglia di processori, più la scheda grafica: al momento giusto si carica quella che va bene.
$dellaVoce = @('ggml-base.dll') + ('x64', 'sse42', 'sandybridge', 'haswell', 'skylakex', 'cannonlake', 'cascadelake', 'icelake', 'alderlake' | ForEach-Object { "ggml-cpu-$_.dll" }) + 'ggml-vulkan.dll', 'ggml.dll', 'transcribe.dll'
if (Mancano $dellaVoce) {
  Prendi 'transcribe.whl' '962831b15077339d2b2fbf3a70d8ade163e67941577f5ffbee3797e5a7d20d4f' `
    'https://files.pythonhosted.org/packages/c1/f5/ec28c26e2b922bf108620beff7526b222820f6ed9608ab3216de38f7cb8f/transcribe_cpp_native-0.6.0-py3-none-win_amd64.whl'
  Estrai 'transcribe.whl' $dellaVoce
}
if (Mancano 'onnxruntime.dll') {
  Prendi 'onnxruntime.whl' 'efe7456952c243a05a53d5b8732953625144642c2f3989094277f6217f0c0c40' `
    'https://files.pythonhosted.org/packages/a9/3e/27039badc39a1b01628b6b40b1ff1bf4a886e6dfb2f311c483606b7c86f7/onnxruntime-1.32.0-cp312-cp312-win_amd64.whl'
  Estrai 'onnxruntime.whl' 'onnxruntime.dll'
}
Bene 'Modello e librerie della voce'

$impostazioni = "$radice\.env"
if (-not [IO.File]::Exists($impostazioni)) {
  Copy-Item -LiteralPath "$radice\.env.example" -Destination $impostazioni
  # Lo leggono solo il tuo utente e Windows.
  Fuori { & "$sistema\icacls.exe" $impostazioni /inheritance:r /grant:r "*$([Security.Principal.WindowsIdentity]::GetCurrent().User.Value):F" '*S-1-5-18:F' /q *> $null }
  Bene 'Creato .env, dove stanno le tue chiavi'
}
function Chiave { [regex]::Match([IO.File]::ReadAllText($impostazioni), '(?m)^FISH_AUDIO_API_KEY=[ \t"'']*([^\s"'']+)').Groups[1].Value }
if ($chiede -and -not (Chiave)) {
  Write-Host "`nLa voce di Ultron è di Fish Audio. La chiave si crea su https://fish.audio/app/api-keys/"
  $scritta = Read-Host 'Incolla qui la chiave e premi Invio (non si vede mentre la scrivi). Solo Invio per farlo dopo' -AsSecureString
  $scritta = (New-Object Net.NetworkCredential '', $scritta).Password.Trim()
  if ($scritta -match '^[\w.\-]+$') {
    $testo = [IO.File]::ReadAllText($impostazioni)
    if ($testo -match '(?m)^FISH_AUDIO_API_KEY=') { $testo = $testo -replace '(?m)^FISH_AUDIO_API_KEY=[^\r\n]*', "FISH_AUDIO_API_KEY=$scritta" }
    else { $testo = $testo.TrimEnd() + "`r`nFISH_AUDIO_API_KEY=$scritta`r`n" }
    [IO.File]::WriteAllText($impostazioni, $testo, (New-Object Text.UTF8Encoding $false))
    Bene 'Chiave scritta in .env'
  }
  elseif ($scritta) { Nota 'Questa non sembra una chiave: non l''ho scritta.' }
}

Write-Host "`nCompilo Ultron. La prima volta ci vuole qualche minuto.`n"
& "$PSScriptRoot\compila.ps1"
if ($LASTEXITCODE -ne 0) { Basta 'La compilazione si è fermata. Il motivo è qui sopra.' }
Write-Host
Bene 'Ultron è pronto'

if ($chiede) {
  $collegamento = "$([Environment]::GetFolderPath('Desktop'))\Ultron.lnk"
  if (-not [IO.File]::Exists($collegamento) -and (Read-Host "`nVuoi l'icona di Ultron sul desktop? Scrivi s per averla") -match '^\s*s') {
    $icona = (New-Object -ComObject WScript.Shell).CreateShortcut($collegamento)
    $icona.TargetPath = "$radice\Avvia Ultron.cmd"
    $icona.WorkingDirectory = $radice
    $icona.IconLocation = "$radice\target\release\ultron.exe,0"
    $icona.Save()
    Bene 'Icona sul desktop'
  }
}
if (-not (Chiave)) {
  Write-Host "`nAdesso metti la chiave di Fish Audio nel file .env, dopo FISH_AUDIO_API_KEY=. Si apre con: notepad `"$impostazioni`""
  Write-Host 'Poi fai doppio clic su «Avvia Ultron.cmd».'
}
else { Write-Host "`nFai doppio clic su «Avvia Ultron.cmd»." }
Write-Host 'Se Ultron non ti sente: Impostazioni, Privacy e sicurezza, Microfono, «Consenti alle app desktop di accedere al microfono».'
exit 0
