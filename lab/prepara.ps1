$ErrorActionPreference = 'Continue'
git config --global --add safe.directory '*'
rustup target add x86_64-pc-windows-msvc
rustc -vV
if (Get-Command Set-DisplayResolution -ErrorAction SilentlyContinue) { Set-DisplayResolution -Width 1920 -Height 1080 -Force }
Get-CimInstance Win32_VideoController | Format-List Name, CurrentHorizontalResolution, CurrentVerticalResolution
Get-CimInstance Win32_Processor | Format-List Name, NumberOfLogicalProcessors
