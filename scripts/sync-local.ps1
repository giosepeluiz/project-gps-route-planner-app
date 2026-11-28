# Espelha o projeto do Google Drive para uma pasta local, sem as pastas de build.
# O código-fonte continua sendo o do Drive; compile e rode sempre na cópia local.
param([string]$Destino = "C:\dev\rotas-app")

$origem = Split-Path -Parent $PSScriptRoot
robocopy $origem $Destino /MIR /NFL /NDL /NJH /NJS /NP `
  /XD node_modules target dist .git gen\schemas maplibre .gradle build .idea `
  /XF *.tmp desktop.ini local.properties | Out-Null
# Códigos 0 a 7 do robocopy são sucesso.
if ($LASTEXITCODE -ge 8) { throw "robocopy falhou ($LASTEXITCODE)" }
Write-Host "Copiado para $Destino"
exit 0
