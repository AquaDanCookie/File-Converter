@echo off
cd /d "%TEMP%"
rem Uninstalling deletes this file. (goto) ends the batch file first, and the rest of the line still runs.
(goto) 2>nul & (powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %* && set "code=0" || set "code=1") & (if not defined CI pause) & call cmd /d /c exit %%code%%
