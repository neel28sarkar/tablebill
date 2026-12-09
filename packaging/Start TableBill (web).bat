@echo off
rem Start TableBill as a web app and open it in your browser. Keep this window open while you use TableBill.
title TableBill
set "HERE=%~dp0"
set "EXE=%HERE%bin\windows-x64\tablebill-server.exe"
if /i "%PROCESSOR_ARCHITECTURE%"=="ARM64" if exist "%HERE%bin\windows-arm64\tablebill-server.exe" set "EXE=%HERE%bin\windows-arm64\tablebill-server.exe"
if not exist "%EXE%" (
  echo TableBill for Windows is not in this folder yet.
  echo Run "Build installer (Windows).bat" once, or download tablebill-server from the Releases page.
  pause & exit /b 1
)
echo.
echo   TableBill is starting. Your browser opens in a moment.
echo   Waiter phones: run "Start TableBill for waiter phones (web).bat" instead.
echo   Close this window to stop TableBill.
echo.
"%EXE%" --open %*
