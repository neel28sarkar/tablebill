@echo off
rem Start TableBill as a web app and open it in your browser. Keep this window open while you use TableBill.
title TableBill
set "HERE=%~dp0"
rem Pick the native program for this PC (ARM laptops get the ARM one, never emulation).
set "ARCH=%PROCESSOR_ARCHITECTURE%"
if defined PROCESSOR_ARCHITEW6432 set "ARCH=%PROCESSOR_ARCHITEW6432%"
rem Windows version from "Microsoft Windows [Version 6.1.7601]": 6 = Windows 7/8, 10 = Windows 10/11.
set "WINVER=10"
for /f "tokens=4 delims=[]. " %%v in ('ver') do set "WINVER=%%v"
set "OLDWIN="
if %WINVER% LSS 10 set "OLDWIN=1"
set "EXE=%HERE%bin\windows-x64\tablebill-server.exe"
if /i "%ARCH%"=="ARM64" set "EXE=%HERE%bin\windows-arm64\tablebill-server.exe"
rem Windows 7/8, and any 32-bit Windows, use the programs made for them.
if defined OLDWIN if /i "%ARCH%"=="AMD64" set "EXE=%HERE%bin\windows7-x64\tablebill-server.exe"
if /i "%ARCH%"=="x86" set "EXE=%HERE%bin\windows7-x86\tablebill-server.exe"
if not exist "%EXE%" (
  echo TableBill for this PC is not in this folder.
  echo Download the web app again from https://neel28sarkar.github.io/tablebill/
  pause & exit /b 1
)
echo.
echo   TableBill is starting. Your browser opens in a moment.
echo   Waiter phones: run "Start TableBill for waiter phones (web).bat" instead.
echo   Close this window to stop TableBill.
echo.
if defined OLDWIN (
  echo   Windows 7 or 8: open TableBill in Google Chrome ^(version 109^) or Firefox.
  echo   Internet Explorer cannot run TableBill.
  echo.
)
"%EXE%" --open %*
