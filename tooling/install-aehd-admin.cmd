@echo off
setlocal
title Install AEHD (Android Emulator Hypervisor Driver)

net session >nul 2>&1
if ERRORLEVEL 1 (
    echo.
    echo [ERROR] This script must run as Administrator.
    echo         Right-click this file and choose "Run as administrator".
    echo.
    pause
    exit /b 1
)

echo ============================================================
echo  Installing AEHD driver for Android Emulator
echo ============================================================
echo.

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0emulator-accel.ps1" -InstallAEHD

echo.
echo ============================================================
echo  Done. Press any key to close.
echo ============================================================
pause >nul
