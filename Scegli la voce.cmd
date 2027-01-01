@echo off
rem Apre nel browser la pagina per scegliere la voce di Ultron. La pagina si spegne da sola.
setlocal
set "app=%~dp0target\release\ultron.exe"
if not exist "%app%" (
  echo Manca la versione compilata. Fai prima doppio clic su "Installa Ultron.cmd".
  pause
  exit /b 1
)
start "" "%app%" --voci
