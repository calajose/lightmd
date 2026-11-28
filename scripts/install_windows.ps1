#Requires -Version 5.1
<#
.SYNOPSIS
    Instalador de LightMD Viewer para Windows (64 bits).

.DESCRIPTION
    Compila el binario en modo release optimizado para la CPU del equipo
    (target-cpu=native), lo instala en %LOCALAPPDATA%\lightmd\bin y crea un
    acceso directo en el Menú de inicio.

.PARAMETER RegisterMd
    Asocia la extensión .md con LightMD para el usuario actual (HKCU, sin
    permisos de administrador).

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\install_windows.ps1

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\install_windows.ps1 -RegisterMd
#>

[CmdletBinding()]
param(
    [switch]$RegisterMd
)

$ErrorActionPreference = "Stop"

function Info($msg)  { Write-Host "[INFO] $msg" -ForegroundColor Green }
function Warn($msg)  { Write-Host "[WARN] $msg" -ForegroundColor Yellow }
function Fail($msg)  { Write-Host "[ERROR] $msg" -ForegroundColor Red; exit 1 }

# $PSScriptRoot = scripts\
$ProjectDir = Split-Path -Parent $PSScriptRoot
$Base = Join-Path $env:LOCALAPPDATA "lightmd"
$BinDir = Join-Path $Base "bin"
$Exe = Join-Path $BinDir "lightmd.exe"
$Built = Join-Path $ProjectDir "target\release\lightmd.exe"

Info "Comprobando requisitos de compilacion Rust..."

if (-not (Get-Command cargo -ErrorSilentlyContinue)) {
    Fail "No se encontro 'cargo' (toolchain de Rust). Instala Rust desde https://rustup.rs y reinicia la terminal."
}

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

Info "Compilando binario nativo de LightMD (release, optimizado para esta CPU)..."
$env:RUSTFLAGS = "-C target-cpu=native"
Push-Location $ProjectDir
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { Fail "La compilacion ha fallado (codigo $LASTEXITCODE)." }
} finally {
    Pop-Location
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
}

if (-not (Test-Path $Built)) {
    Fail "No se encontro el binario compilado en $Built"
}

Copy-Item -Force $Built $Exe
Info "Binario instalado en $Exe"

# Acceso directo en el Menú de inicio
$Shell = New-Object -ComObject WScript.Shell
$StartMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$ShortcutPath = Join-Path $StartMenu "LightMD.lnk"
$Shortcut = $Shell.CreateShortcut($ShortcutPath)
$Shortcut.TargetPath = $Exe
$Shortcut.WorkingDirectory = $BinDir
$Shortcut.Description = "Visor Markdown ultraligero en Rust"
$Shortcut.Save()
Info "Acceso directo creado: $ShortcutPath"

if ($RegisterMd) {
    $ProgId = "LightMD.Markdown"
    $Command = '"' + $Exe + '" "%1"'

    New-Item -Path "HKCU:\Software\Classes\$ProgId" -Force | Out-Null
    Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId" -Name "(default)" -Value "Documento Markdown (LightMD)"
    New-Item -Path "HKCU:\Software\Classes\$ProgId\shell\open\command" -Force | Out-Null
    Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId\shell\open\command" -Name "(default)" -Value $Command

    New-Item -Path "HKCU:\Software\Classes\.md" -Force | Out-Null
    Set-ItemProperty -Path "HKCU:\Software\Classes\.md" -Name "(default)" -Value $ProgId
    Info "Extension .md asociada a LightMD (usuario actual)."
} else {
    Warn "Para asociar .md con LightMD vuelve a ejecutar con -RegisterMd"
}

$Version = & $Exe --version
Info "Instalacion completada ($Version)"
Write-Host ""
Info "Ejecuta:  $Exe"
Info "O busca 'LightMD' en el Menu de inicio."
