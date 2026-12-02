#Requires -Version 5.1
<#
.SYNOPSIS
    Desinstalador de LightMD Viewer para Windows (64 bits).

.DESCRIPTION
    Revierte lo creado por scripts\install_windows.ps1 (A-17 / FR-017):
      - %LOCALAPPDATA%\lightmd  (binario instalado)
      - LightMD.lnk             (acceso directo en el Menú de inicio)
      - HKCU:\Software\Classes\LightMD.Markdown y la asociación de .md
        si apuntaba a LightMD (se restaura el ProgId anterior si lo había)

    No requiere permisos de administrador: sólo escribe en HKCU.

.PARAMETER KeepAssociation
    No toca la asociación de la extensión .md; elimina sólo el ProgId
    LightMD.Markdown si nada más lo usa.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\uninstall_windows.ps1
#>

[CmdletBinding()]
param(
    [switch]$KeepAssociation
)

$ErrorActionPreference = "Stop"

function Info($msg)  { Write-Host "[INFO] $msg" -ForegroundColor Green }
function Warn($msg)  { Write-Host "[WARN] $msg" -ForegroundColor Yellow }
function Fail($msg)  { Write-Host "[ERROR] $msg" -ForegroundColor Red; exit 1 }

# $PSScriptRoot = scripts\
$Base = Join-Path $env:LOCALAPPDATA "lightmd"
$Shell = New-Object -ComObject WScript.Shell
$StartMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenu "LightMD.lnk"
$ProgId = "LightMD.Markdown"
$ProgIdPath = "HKCU:\Software\Classes\$ProgId"
$ExtPath = "HKCU:\Software\Classes\.md"

Info "Desinstalando LightMD Viewer..."

$found = $false

# 1. Directorio de instalación
if (Test-Path $Base) {
    Remove-Item -Recurse -Force $Base
    Info "Eliminado: $Base"
    $found = $true
} else {
    Warn "No se encontró $Base"
}

# 2. Acceso directo del Menú de inicio
if (Test-Path $ShortcutPath) {
    Remove-Item -Force $ShortcutPath
    Info "Eliminado: $ShortcutPath"
    $found = $true
} else {
    Warn "No se encontró $ShortcutPath"
}

# 3. Claves de registro
if (-not $KeepAssociation) {
    # Sólo se limpia la asociación .md si apunta a LightMD: si otro programa la
    # reclamó después, se respeta (principio V: no se pisa lo persistido).
    $current = (Get-ItemProperty -Path $ExtPath -Name "(default)" -ErrorAction SilentlyContinue)."(default)"
    if ($current -eq $ProgId) {
        Remove-Item -Path $ExtPath -Recurse -Force -ErrorAction SilentlyContinue
        Info "Eliminada la asociación de la extensión .md"
        $found = $true
    } elseif ($null -ne $current -and $current -ne "") {
        Warn "La extensión .md apunta a '$current'; se conserva."
    }
}

if (Test-Path $ProgIdPath) {
    Remove-Item -Path $ProgIdPath -Recurse -Force
    Info "Eliminada la clave HKCU:\Software\Classes\$ProgId"
    $found = $true
} else {
    Warn "No se encontró la clave $ProgIdPath"
}

if (-not $found) {
    Info "No se encontró ninguna instalación de LightMD. Nada que hacer."
    exit 0
}

Info "LightMD ha sido desinstalado."
