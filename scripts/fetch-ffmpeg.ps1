<#
.SYNOPSIS
  Descarga FFmpeg (compilación LGPL para Windows x64) en src-tauri/binaries/ffmpeg,
  desde donde se incluye en el instalador de Astra.

.DESCRIPTION
  Se usa la compilación LGPL de BtbN (https://github.com/BtbN/FFmpeg-Builds), que
  no contiene componentes GPL (como x264/x265). Así Astra puede distribuirse sin
  quedar sujeta a la GPL. Ver docs/LICENSES.md.

  Durante el desarrollo también vale cualquier FFmpeg en el PATH, o la variable
  de entorno ASTRA_FFMPEG_DIR apuntando a una carpeta con ffmpeg.exe y ffprobe.exe.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/fetch-ffmpeg.ps1
#>
param(
  [string]$Release = "latest",
  [string]$Asset = "ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "src-tauri/binaries/ffmpeg"
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("astra-ffmpeg-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $dest, $tmp | Out-Null

$url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/$Release/$Asset"
$zip = Join-Path $tmp "ffmpeg.zip"
Write-Host "Descargando $url"
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing

Write-Host "Descomprimiendo"
Expand-Archive -Path $zip -DestinationPath $tmp -Force
$bin = Get-ChildItem -Path $tmp -Recurse -Directory -Filter bin | Select-Object -First 1
if (-not $bin) { throw "El archivo descargado no contiene la carpeta bin" }

# Ejecutables y las DLL compartidas (la compilación «shared» enlaza dinámicamente,
# como exige la LGPL para poder sustituir las librerías).
Get-ChildItem -Path $dest -Exclude ".gitkeep" | Remove-Item -Recurse -Force
Copy-Item -Path (Join-Path $bin.FullName "*") -Destination $dest -Include "ffmpeg.exe", "ffprobe.exe", "*.dll"
$license = Get-ChildItem -Path $tmp -Recurse -File -Filter "LICENSE*" | Select-Object -First 1
if ($license) { Copy-Item $license.FullName (Join-Path $dest "FFMPEG-LICENSE.txt") }

& (Join-Path $dest "ffmpeg.exe") -hide_banner -version | Select-Object -First 1
Remove-Item -Recurse -Force $tmp
Write-Host "FFmpeg listo en $dest"
