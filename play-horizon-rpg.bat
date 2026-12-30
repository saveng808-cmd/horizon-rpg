@echo off
setlocal enabledelayedexpansion
title Horizon RPG Edition (Estilo Hytale)

set "REPO_DIR=%~dp0"
set "EXE=%REPO_DIR%horizon-client.exe"
if not exist "%EXE%" set "EXE=%REPO_DIR%target\fast\horizon-client.exe"
if not exist "%EXE%" set "EXE=%REPO_DIR%target\release\horizon-client.exe"
if not exist "%EXE%" set "EXE=%REPO_DIR%target\debug\horizon-client.exe"

if not exist "%EXE%" (
    echo [ERROR] No se encontro horizon-client.exe compilado.
    echo Ejecuta primero: cargo build --profile fast -p horizon-game
    pause
    exit /b 1
)

set "RES="
if exist "%REPO_DIR%.local\horizon-client\26.4.1\horizon-resources.json" (
    set "RES=%REPO_DIR%.local\horizon-client\26.4.1"
)

if "%RES%"=="" (
    for /d %%V in ("%APPDATA%\horizon-launcher\versions\*") do (
        if exist "%%~fV\.local\horizon-client\26.4.1\horizon-resources.json" (
            set "RES=%%~fV\.local\horizon-client\26.4.1"
        )
    )
)

if "%RES%"=="" (
    for /d %%V in ("%LOCALAPPDATA%\horizon-launcher\versions\*") do (
        if exist "%%~fV\.local\horizon-client\26.4.1\horizon-resources.json" (
            set "RES=%%~fV\.local\horizon-client\26.4.1"
        )
    )
)

if "%RES%"=="" (
    echo ====================================================================
    echo  No se encontraron los recursos preparados de Minecraft 26.4.1.
    echo ====================================================================
    echo.
    echo  1. Abre el Horizon Launcher oficial e inicia sesion con tu cuenta
    echo     de Microsoft que tiene Minecraft: Java Edition.
    echo  2. Deja que prepare la version 26.4.1 (descargara assets y sonidos).
    echo  3. Vuelve a ejecutar este archivo play-horizon-rpg.bat!
    echo.
    pause
    exit /b 1
)

echo ====================================================================
echo  Iniciando Horizon RPG Edition...
echo  Ejecutable: %EXE%
echo  Recursos:   %RES%
echo ====================================================================
echo  Controles RPG:
echo    [R] Dodge Roll   ^| [Z][X][C][V] Habilidades de Clase
echo    [K] Hoja Heroe   ^| /rpg help en el chat
echo ====================================================================
"%EXE%" --resources "%RES%" %*
