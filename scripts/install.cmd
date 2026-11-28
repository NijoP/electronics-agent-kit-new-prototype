@echo off
rem EAK installer for CMD: runs install.ps1 next to this file (or downloads it). Arguments pass through, e.g.
rem   install.cmd update   /   install.cmd install -Version v0.2.0-rc.1 (downloaded copy: use EAK_COMMAND, EAK_VERSION).
if exist "%~dp0install.ps1" (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/NijoP/electronics-agent-kit-new-prototype/main/scripts/install.ps1 | iex; exit $LASTEXITCODE"
)
exit /b %ERRORLEVEL%
