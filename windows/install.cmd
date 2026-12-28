@echo off
rem One block, because uninstalling deletes this file while it runs.
(
    powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
    call set "code=%%errorlevel%%"
    echo.
    if not defined CI pause
    call exit /b %%code%%
    exit /b
)
