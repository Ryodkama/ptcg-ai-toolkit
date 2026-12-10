@echo off
rem Install ptcg from the GitHub Release (Windows CMD). Runs install.ps1 with PowerShell.
rem
rem   curl -fsSL https://raw.githubusercontent.com/Ryodkama/ptcg-ai-toolkit/main/install.cmd -o install.cmd && install.cmd && del install.cmd
setlocal
if "%PTCG_REPO%"=="" set "PTCG_REPO=Ryodkama/ptcg-ai-toolkit"
powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/%PTCG_REPO%/main/install.ps1 | iex"
exit /b %ERRORLEVEL%
