# La pagina della voce: la apre Ultron, crea una voce da una registrazione e riaccende Ultron con quella.
Start-Process cmd -ArgumentList '/c call "Scegli la voce.cmd" <nul' -WindowStyle Hidden
Start-Sleep 5
$porta = (Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { (Get-Process -Id $_.OwningProcess).Name -eq 'ultron' -and $_.LocalAddress -eq '127.0.0.1' }).LocalPort
"porta $porta"
$qui = "http://127.0.0.1:$(@($porta)[0])"
(Invoke-RestMethod "$qui/voci") | ConvertTo-Json -Depth 5
powershell -NoProfile -ExecutionPolicy Bypass -File lab/foto.ps1 esiti/pagina-voci.jpg
$audio = [Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD/lab/voci/chi.wav"))
$corpo = @{ nome = 'prova'; testo = 'Chi sei e che cosa sai fare?'; tipo = 'wav'; audio = $audio } | ConvertTo-Json
try { Invoke-RestMethod "$qui/crea" -Method Post -Headers @{ Origin = $qui } -ContentType 'application/json' -Body ([Text.Encoding]::UTF8.GetBytes($corpo)) | ConvertTo-Json } catch { "crea: $($_.ErrorDetails.Message) $_" }
$prima = (Get-Process ultron | Sort-Object StartTime | ForEach-Object Id) -join ' '
$da = Get-Date
try { Invoke-RestMethod "$qui/usa" -Method Post -Headers @{ Origin = $qui } -Body 's3-pro campione:prova' -TimeoutSec 90 | ConvertTo-Json -Depth 5 } catch { "usa: $($_.ErrorDetails.Message) $_" }
"prima $prima, dopo $((Get-Process ultron | Sort-Object StartTime | ForEach-Object Id) -join ' '), in $([int]((Get-Date) - $da).TotalSeconds) s"
