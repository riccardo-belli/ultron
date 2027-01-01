@echo off
rem Accende Ultron.
setlocal
rem Senza questa riga, da PowerShell 7 quello di Windows non trova i suoi comandi.
set "PSModulePath="
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\avvia.ps1"
set "esito=%errorlevel%"
if not "%esito%"=="0" pause
exit /b %esito%
