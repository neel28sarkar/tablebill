@echo off
rem Start TableBill as a web app and open it in your browser. Keep this window open while you use TableBill.
title TableBill
set "HERE=%~dp0"
rem Pick the native program for this PC (ARM laptops get the ARM one, never emulation).
set "ARCH=%PROCESSOR_ARCHITECTURE%"
if defined PROCESSOR_ARCHITEW6432 set "ARCH=%PROCESSOR_ARCHITEW6432%"
set "EXE=%HERE%bin\windows-x64\tablebill-server.exe"
if /i "%ARCH%"=="ARM64" set "EXE=%HERE%bin\windows-arm64\tablebill-server.exe"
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
"%EXE%" --open %*
