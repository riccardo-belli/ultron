# Compila Ultron con le versioni esatte delle librerie scritte in Cargo.lock.
$ErrorActionPreference = 'Stop'
$radice = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $radice
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
# Il programma deve finire in target\release, dove lo cercano gli avvii.
$env:CARGO_TARGET_DIR = $null
$env:CARGO_BUILD_TARGET = $null

if (-not (Get-Command rustup.exe -CommandType Application -ErrorAction SilentlyContinue)) {
  Write-Host 'Manca Rust. Lancia «Installa Ultron.cmd», che ti dice come metterlo.'
  exit 1
}
# Windows non lascia cambiare un programma mentre è aperto.
$app = "$radice\target\release\ultron.exe"
if (Get-Process -Name ultron -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $app }) {
  Write-Host 'Ultron è aperto. Apri il centro di controllo, premi Esci e riprova.'
  Write-Host 'Se è aperta la finestra «Prepara Ultron», chiudila.'
  Write-Host 'Se hai aperto da poco la pagina della voce, si spegne da sola dopo mezz''ora. Puoi chiuderla da Gestione attività: si chiama ultron.exe.'
  exit 1
}

# Da qui parlano rustup e cargo: i loro avanzamenti non sono errori. Conta il codice di uscita.
$ErrorActionPreference = 'Continue'
# La versione di Rust sta in rust-toolchain.toml. La prima volta si scarica. Anche su ARM si usa quella x64:
# le librerie che capiscono la voce per ARM non ci sono e Windows fa girare i programmi x64.
$canale = (Select-String -LiteralPath "$radice\rust-toolchain.toml" -Pattern '^channel = "(.+)"').Matches[0].Groups[1].Value
$rust = "$canale-x86_64-pc-windows-msvc"
if (-not ((& rustup.exe toolchain list) -match "^$([regex]::Escape($rust))( |$)")) {
  $altro = @(if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { '--force-non-host' })
  & rustup.exe toolchain install $rust --profile minimal --no-self-update @altro
  if ($LASTEXITCODE -ne 0) { exit 1 }
}
& rustup.exe run $rust cargo build --release --locked -p ultron @args
exit $LASTEXITCODE
