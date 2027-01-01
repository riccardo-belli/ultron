@echo off
rem Apre la finestra che accompagna la prima accensione: chiavi, voce, permessi.
setlocal
set "app=%~dp0target\release\ultron.exe"
if not exist "%app%" (
  echo Manca la versione compilata. Fai prima doppio clic su "Installa Ultron.cmd".
  pause
  exit /b 1
)
start "" "%app%" --prepara
