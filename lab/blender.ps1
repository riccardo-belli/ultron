# Blender vero, dal sito di Blender, con la grafica fatta dal processore (Mesa): qui non c'è una scheda video.
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$da = "$env:RUNNER_TEMP\blender"; New-Item -ItemType Directory $da -Force | Out-Null
function Prendi($indirizzo, $file, $impronta) {
    if (-not (Test-Path "$da\$file")) { Invoke-WebRequest $indirizzo -OutFile "$da\$file" -UseBasicParsing }
    if ((Get-FileHash "$da\$file").Hash -ne $impronta) { "$file impronta diversa, mi fermo"; exit 1 }
}
Prendi 'https://download.blender.org/release/Blender5.3/blender-5.3.1-windows-x64.msi' 'blender.msi' '7FEE8F729B655C758097C70800D0E9C582F7308B6C619647D1CF0BFBE423E8B0'
Prendi 'https://github.com/pal1000/mesa-dist-win/releases/download/26.3.3/mesa3d-26.3.3-release-msvc.7z' 'mesa.7z' '13E1EAC06EAE95235D9FC539479E76249AAE620073DB2A9F3724C25A4D92F48C'
$p = Start-Process msiexec -ArgumentList "/i `"$da\blender.msi`" ALLUSERS=1 /qn /norestart" -PassThru -Wait; "msiexec $($p.ExitCode)"
$b = (Get-ChildItem "$env:ProgramFiles\Blender Foundation" -Recurse -Filter blender.exe | Select-Object -First 1).DirectoryName; $b
7z x "$da\mesa.7z" "-o$da\mesa" -y | Select-Object -Last 2
Get-ChildItem "$da\mesa\x64" | Where-Object { $_.Name -match '^(opengl32|libgallium_wgl|libglapi|dxil)\.dll$' } | ForEach-Object { Copy-Item $_.FullName $b; $_.Name }
& "$b\blender.exe" --version | Select-Object -First 1
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter '*lender*' | ForEach-Object FullName
