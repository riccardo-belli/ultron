$da = Get-Date
$ora = git rev-parse HEAD
while ($true) {
    git fetch -q origin laboratorio 2>$null
    $nuovo = git rev-parse FETCH_HEAD
    if ($nuovo -ne $ora) {
        git reset -q --hard $nuovo
        if (Test-Path lab/fine) { "FINE=1" >> $env:GITHUB_ENV }
        git log --oneline -1
        exit 0
    }
    if (((Get-Date) - $da).TotalMinutes -gt 120) { "FINE=1" >> $env:GITHUB_ENV; exit 0 }
    Start-Sleep -Seconds 6
}
