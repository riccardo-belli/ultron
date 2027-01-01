@echo off
rem Prepara Ultron da zero. Rilancialo quando vuoi.
setlocal
rem Senza questa riga, da PowerShell 7 quello di Windows non trova i suoi comandi.
set "PSModulePath="
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\installa.ps1"
set "esito=%errorlevel%"
pause
exit /b %esito%
