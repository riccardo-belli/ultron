# Queste macchine non hanno casse: ne mettono una finta, aperta (Scream, licenza MS-PL), fissata con la sua impronta.
$ErrorActionPreference = 'Continue'
$da = "$env:RUNNER_TEMP\scream"; New-Item -ItemType Directory $da -Force | Out-Null
Invoke-WebRequest 'https://github.com/duncanthrax/scream/releases/download/4.0/Scream4.0.zip' -OutFile "$da\s.zip" -UseBasicParsing
if ((Get-FileHash "$da\s.zip").Hash -ne 'FA33E25F9A46C61E4E0CD83362C51C3D2A45C6FE4091AAD7507E240E40F1A520') { 'impronta diversa, mi fermo'; exit 1 }
Expand-Archive "$da\s.zip" $da -Force
$c = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:PROCESSOR_ARCHITEW6432 -eq 'ARM64') { 'arm64' } else { 'x64' }
$firma = (Get-AuthenticodeSignature "$da\Install\driver\$c\Scream.sys").SignerCertificate
"$c firma $($firma.Subject)"
foreach ($dove in 'TrustedPublisher', 'Root') { $n = New-Object Security.Cryptography.X509Certificates.X509Store $dove, 'LocalMachine'; $n.Open('ReadWrite'); $n.Add($firma); $n.Close() }
Push-Location "$da\Install\driver\$c"
$d = Start-Process "$da\Install\helpers\devcon-$c.exe" -ArgumentList 'install Scream.inf *Scream' -NoNewWindow -PassThru; $null = $d.Handle
if (-not $d.WaitForExit(90000)) { $d.Kill(); 'devcon fermo' } else { "devcon $($d.ExitCode)" }
Pop-Location
Set-Service AudioEndpointBuilder -StartupType Automatic; Set-Service Audiosrv -StartupType Automatic
Start-Service AudioEndpointBuilder; Start-Service Audiosrv; Start-Sleep 4
Get-Service Audiosrv, AudioEndpointBuilder | Format-Table Name, Status
Get-PnpDevice -Class MEDIA, AudioEndpoint -ErrorAction SilentlyContinue | Format-Table Status, Class, FriendlyName -AutoSize
