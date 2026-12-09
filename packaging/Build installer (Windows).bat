@echo off
setlocal EnableDelayedExpansion
rem TableBill - build the Windows installers (x64 and ARM64).
rem Double-click this file. The first run installs the build tools (about 20-40 minutes).
rem Building happens in %LOCALAPPDATA%\TableBill-build (outside OneDrive);
rem the finished installers are copied to the "Installers" folder next to this file.

title TableBill - building the Windows installer
set "HERE=%~dp0"
set "SRC=%HERE%Source"
set "WORK=%LOCALAPPDATA%\TableBill-build"
set "OUT=%HERE%Installers"
echo.
echo   TableBill - building the Windows installer
echo   ==========================================
echo.
if not exist "%SRC%" ( echo The Source folder is missing next to this file. & pause & exit /b 1 )

where winget >nul 2>nul || ( echo Please update "App Installer" from the Microsoft Store, then run this again. & pause & exit /b 1 )

echo Checking build tools (Windows may ask for permission)...
where cargo >nul 2>nul || winget install -e --id Rustlang.Rustup --accept-package-agreements --accept-source-agreements
where node >nul 2>nul || winget install -e --id OpenJS.NodeJS.LTS --accept-package-agreements --accept-source-agreements
where perl >nul 2>nul || winget install -e --id StrawberryPerl.StrawberryPerl --accept-package-agreements --accept-source-agreements
where nasm >nul 2>nul || winget install -e --id NASM.NASM --accept-package-agreements --accept-source-agreements
if not exist "%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" (
  winget install -e --id Microsoft.VisualStudio.2022.BuildTools --accept-package-agreements --accept-source-agreements --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --add Microsoft.VisualStudio.Component.VC.Tools.ARM64 --includeRecommended"
)
rem Pick up the new tools without reopening the window
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin;%ProgramFiles%\nodejs;%ProgramFiles%\NASM;C:\Strawberry\perl\bin"
where cargo >nul 2>nul || ( echo Tools were installed. Please close this window and double-click the file again. & pause & exit /b 1 )
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc

echo Copying the source to %WORK% ...
robocopy "%SRC%" "%WORK%\src" /MIR /XD target node_modules dist /NFL /NDL /NJH /NJS >nul
cd /d "%WORK%\src"

echo Building the screens...
call npm ci --prefix ui --no-fund --no-audit || goto :fail
call npm run build --prefix ui || goto :fail
call npm ci --prefix apps\desktop --no-fund --no-audit || goto :fail

set "CARGO_TARGET_DIR=%WORK%\target"
if not exist "%OUT%" mkdir "%OUT%"
for /f %%d in ('powershell -NoProfile -Command "Get-Date -Format yyyy-MM-dd"') do set "TODAY=%%d"

for %%T in (x86_64-pc-windows-msvc aarch64-pc-windows-msvc) do (
  echo.
  echo Building for %%T ...
  call npm run tauri --prefix apps\desktop -- build --target %%T || goto :fail
  cargo build --release -p tablebill-server --target %%T || goto :fail
  for %%F in ("%WORK%\target\%%T\release\bundle\nsis\*.exe") do copy /y "%%F" "%OUT%\!TODAY!_%%~nxF" >nul
  for %%F in ("%WORK%\target\%%T\release\bundle\msi\*.msi") do copy /y "%%F" "%OUT%\!TODAY!_%%~nxF" >nul
)
if not exist "%HERE%Web app\bin\windows-x64" mkdir "%HERE%Web app\bin\windows-x64"
if not exist "%HERE%Web app\bin\windows-arm64" mkdir "%HERE%Web app\bin\windows-arm64"
copy /y "%WORK%\target\x86_64-pc-windows-msvc\release\tablebill-server.exe" "%HERE%Web app\bin\windows-x64\" >nul
copy /y "%WORK%\target\aarch64-pc-windows-msvc\release\tablebill-server.exe" "%HERE%Web app\bin\windows-arm64\" >nul
echo.
echo   Done! The installers are in: %OUT%
start "" "%OUT%"
pause
exit /b 0

:fail
echo.
echo   The build stopped with an error (see above). Take a screenshot and share it.
pause
exit /b 1
