@echo off
setlocal enabledelayedexpansion
title Horizon RPG — Preparar Recursos y Sonidos (Minecraft 26.4.1)

set "REPO_DIR=%~dp0"
set "PREP=%REPO_DIR%horizon-prepare.exe"
if not exist "%PREP%" set "PREP=%REPO_DIR%target\fast\horizon-prepare.exe"
if not exist "%PREP%" set "PREP=%REPO_DIR%target\release\horizon-prepare.exe"

if not exist "%PREP%" (
    echo [ERROR] No se encontro horizon-prepare.exe junto a este archivo ni en target\fast\.
    pause
    exit /b 1
)

set "SERVER_JAR=%REPO_DIR%.local\server-26.4.1.jar"
if not exist "%SERVER_JAR%" (
    echo [INFO] Descargando server.jar oficial de Minecraft 26.4.1...
    if not exist "%REPO_DIR%.local" mkdir "%REPO_DIR%.local"
    curl.exe -fL -o "%SERVER_JAR%" "https://piston-data.mojang.com/v1/objects/20079a472e74225dc17f924ae69eb7710b372f58/server.jar"
)

echo ====================================================================
echo  1/2 Extrayendo tablas, texturas y modelos de Minecraft 26.4.1...
echo ====================================================================
"%PREP%" --prepare --minecraft-dir "%APPDATA%\.minecraft" --server-jar "%SERVER_JAR%"
if errorlevel 1 (
    echo [ERROR] Fallo la preparacion base. Comprueba que tienes JDK 25 y Minecraft 26.4.1.
    pause
    exit /b 1
)

echo ====================================================================
echo  2/2 Copiando sonidos oficiales (~380 MB) de Minecraft 26.4.1...
echo ====================================================================
"%PREP%" sounds --minecraft-dir "%APPDATA%\.minecraft"
if errorlevel 1 (
    echo [AVISO] Algunos sonidos no se pudieron copiar; el juego funcionara igual.
)

echo.
echo ====================================================================
echo  LISTO! Ya puedes ejecutar play-horizon-rpg.bat para jugar.
echo ====================================================================
pause
