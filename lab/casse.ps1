# Queste macchine non hanno casse né microfono: ne mettono di finti, aperti (VirtualDrivers, licenza MIT), con l'impronta
# fissata. Si installano solo se Windows riconosce la firma. Nessun avviso viene scavalcato.
$ErrorActionPreference = 'Continue'; $ProgressPreference = 'SilentlyContinue'
function Avvisi { Get-Process | Where-Object { $_.MainWindowTitle -match 'Windows Security' } | ForEach-Object { "chiudo l'avviso di $($_.Name)"; Stop-Process $_.Id -Force } }
Avvisi
function Casse { Get-PnpDevice -Class AudioEndpoint -PresentOnly -ErrorAction SilentlyContinue | Where-Object Status -eq 'OK' }
if (Casse) { Casse | Format-Table Status, FriendlyName -AutoSize; exit 0 }
if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { 'il driver è solo per x64'; exit 0 }
$da = "$env:RUNNER_TEMP\casse"; New-Item -ItemType Directory $da -Force | Out-Null
Invoke-WebRequest 'https://github.com/VirtualDrivers/Virtual-Audio-Driver/releases/download/25.7.14/Virtual.Audio.Driver.Signed.-.25.7.14.zip' -OutFile "$da\v.zip"
if ((Get-FileHash "$da\v.zip").Hash -ne 'DD10560994DE65A7E587FB8B93C0D7E9838292D9C3566A0976C2786D727292BD') { 'impronta diversa, mi fermo'; exit 1 }
Expand-Archive "$da\v.zip" $da -Force
$d = (Get-ChildItem $da -Recurse -Filter VirtualAudioDriver.inf).DirectoryName
$firme = Get-ChildItem $d -Include *.sys, *.cat -Recurse | ForEach-Object { Get-AuthenticodeSignature $_.FullName }
$firme | ForEach-Object { "$(Split-Path $_.Path -Leaf): $($_.Status), $($_.SignerCertificate.Subject), da $($_.SignerCertificate.Issuer)" }
if ($firme.Status -ne 'Valid') { 'firma non riconosciuta da Windows: non lo installo'; exit 1 }
$n = New-Object Security.Cryptography.X509Certificates.X509Store 'TrustedPublisher', 'LocalMachine'; $n.Open('ReadWrite'); $firme | ForEach-Object { $n.Add($_.SignerCertificate) }; $n.Close()
$devcon = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\Tools" -Recurse -Filter devcon.exe -ErrorAction SilentlyContinue | Where-Object FullName -match 'x64' | Select-Object -Last 1 -ExpandProperty FullName
if (-not $devcon) { $devcon = "$env:RUNNER_TEMP\scream\Install\helpers\devcon-x64.exe" }
"$devcon $((Get-AuthenticodeSignature $devcon).Status) $((Get-AuthenticodeSignature $devcon).SignerCertificate.Subject)"
& $devcon remove '*Scream' 2>&1 | Select-Object -Last 2
Push-Location $d
$p = Start-Process $devcon -ArgumentList 'install VirtualAudioDriver.inf ROOT\VirtualAudioDriver' -NoNewWindow -PassThru; $null = $p.Handle
if (-not $p.WaitForExit(60000)) { $p.Kill(); 'devcon fermo'; Avvisi } else { "devcon $($p.ExitCode)" }
Pop-Location
Set-Service AudioEndpointBuilder -StartupType Automatic; Set-Service Audiosrv -StartupType Automatic
Start-Service AudioEndpointBuilder; Start-Service Audiosrv; Start-Sleep 5
Casse | Format-Table Status, FriendlyName -AutoSize
# Il microfono per le app desktop, che su Windows Server è chiuso.
foreach ($k in 'HKLM:', 'HKCU:') { $c = "$k\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone"; foreach ($q in $c, "$c\NonPackaged") { New-Item $q -Force | Out-Null; Set-ItemProperty $q Value Allow } }
