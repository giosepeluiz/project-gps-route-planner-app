# Compila o APK de teste do Android na cópia local (nunca dentro do Drive).
# Antes: scripts\sync-local.ps1. Ambiente em docs\AMBIENTE.md.
param([string]$Alvo = "aarch64")

$sdk = "C:\dev\android\sdk"
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:NDK_HOME = "$sdk\ndk\27.2.12479018"
$env:JAVA_HOME = (Get-ChildItem "C:\dev\jdk" -Directory | Where-Object Name -like "jdk-21*" | Select-Object -First 1).FullName
$env:Path = "$env:JAVA_HOME\bin;$env:Path"
$env:CARGO_TARGET_DIR = "C:\dev\cargo-target\rotas-app-android"

# O Java do Gradle abre soquetes de domínio Unix numa pasta temporária. Com a pasta
# temporária do Windows em nome curto (GIOSEP~1) o connect falha ("Unable to
# establish loopback connection"); uma pasta simples resolve.
New-Item -ItemType Directory -Force C:\dev\tmp | Out-Null
$env:JAVA_TOOL_OPTIONS = "-Djdk.net.unixdomain.tmpdir=C:\dev\tmp -Djava.io.tmpdir=C:\dev\tmp"

# APK de teste enxuto: sem símbolos de depuração (o padrão passa de 300 MB).
$env:CARGO_PROFILE_DEV_DEBUG = "0"
$env:CARGO_PROFILE_DEV_STRIP = "symbols"

Set-Location C:\dev\rotas-app\app
New-Item -ItemType Directory -Force C:\dev\logs | Out-Null
npx tauri android build --debug --target $Alvo --apk 2>&1 | Tee-Object -FilePath C:\dev\logs\android-build.log
Write-Host "Fim do build do Android (código $LASTEXITCODE)."
