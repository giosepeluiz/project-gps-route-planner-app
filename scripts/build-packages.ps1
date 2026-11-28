# Atualiza os instaladores e pacotes na pasta build/ da raiz do projeto para a versão atual do
# Cargo.toml, excluindo versões antigas. Todos saem com o rótulo -beta até segunda ordem (sem "teste"):
#   - Routes-Planner-X.Y.Z-beta-linux.AppImage        (Linux — sem linha de comando, via WSL2)
#   - Routes-Planner-X.Y.Z-beta-windows-setup.exe     (Windows — instalável NSIS)
#   - Routes-Planner-X.Y.Z-beta-windows-portable.exe  (Windows — portátil, executável único)
#   - Routes-Planner-X.Y.Z-beta-android.apk           (Android — APK otimizado e assinado)
#   * Routes-Planner-X.Y.Z-beta-macos.dmg é gerado no runner macos-latest (.github/workflows/release.yml).
param(
    [string]$Estagio = "-beta",
    [switch]$PularLinux
)

$ErrorActionPreference = "Stop"
$raiz = Split-Path -Parent $PSScriptRoot
$cargoToml = Get-Content (Join-Path $raiz "Cargo.toml") -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw "Não foi possível ler a versão do Cargo.toml."
}
$versao = $Matches[1]
Write-Host "==> Empacotando Routes Planner $versao$Estagio ..."

# 1. Espelha os fontes para C:\dev\rotas-app
& (Join-Path $PSScriptRoot "sync-local.ps1") -Destino "C:\dev\rotas-app"

# 2. Windows (instalável NSIS + executável portátil)
Write-Host "==> [1/3] Compilando Windows (instalável + portátil)..."
$env:CARGO_TARGET_DIR = "C:\dev\cargo-target\rotas-app"
$nsisDir = "C:\dev\cargo-target\rotas-app\release\bundle\nsis"
if (Test-Path $nsisDir) {
    Get-ChildItem $nsisDir -File | Remove-Item -Force
}
Push-Location "C:\dev\rotas-app\app"
try {
    npx tauri build --ci --bundles nsis
    if ($LASTEXITCODE -ne 0) { throw "Falha no build do Windows ($LASTEXITCODE)." }
} finally {
    Pop-Location
}
$winSetup = Get-ChildItem "$nsisDir\*_${versao}_*-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $winSetup) {
    throw "Instalador NSIS da versão $versao não encontrado em $nsisDir."
}
$winPortable = Get-Item "C:\dev\cargo-target\rotas-app\release\rotas-app.exe"
$portableVer = $winPortable.VersionInfo.ProductVersion
if ($portableVer -notlike "$versao*") {
    throw "Versão do executável portátil ($portableVer) diverge de $versao."
}
Write-Host "    Windows OK: $($winSetup.Name) | Portátil ProductVersion=$portableVer"

# 3. Android (APK release otimizado, assinado)
Write-Host "==> [2/3] Compilando Android (APK release aarch64)..."
$sdk = "C:\dev\android\sdk"
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:NDK_HOME = "$sdk\ndk\27.2.12479018"
$env:JAVA_HOME = (Get-ChildItem "C:\dev\jdk" -Directory | Where-Object Name -like "jdk-21*" | Select-Object -First 1).FullName
$env:Path = "$env:JAVA_HOME\bin;$env:Path"
$env:CARGO_TARGET_DIR = "C:\dev\cargo-target\rotas-app-android"
New-Item -ItemType Directory -Force "C:\dev\tmp" | Out-Null
$env:JAVA_TOOL_OPTIONS = "-Djdk.net.unixdomain.tmpdir=C:\dev\tmp -Djava.io.tmpdir=C:\dev\tmp"

$jniX86 = "C:\dev\rotas-app\app\src-tauri\gen\android\app\src\main\jniLibs\x86_64"
if (Test-Path $jniX86) { Remove-Item -Recurse -Force $jniX86 }
$apkOutDir = "C:\dev\rotas-app\app\src-tauri\gen\android\app\build\outputs\apk"
if (Test-Path $apkOutDir) { Remove-Item -Recurse -Force $apkOutDir }

Push-Location "C:\dev\rotas-app\app"
try {
    npx tauri android build --apk --target aarch64
    if ($LASTEXITCODE -ne 0) { throw "Falha no build do Android ($LASTEXITCODE)." }
} finally {
    Pop-Location
}

$unsignedApk = Get-ChildItem $apkOutDir -Recurse -Filter "*release*unsigned*.apk" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $unsignedApk) {
    $unsignedApk = Get-ChildItem $apkOutDir -Recurse -Filter "*release*.apk" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
}
$tools = "$sdk\build-tools\35.0.0"
$alignedApk = "C:\dev\tmp\rotas-aligned.apk"
$signedApk = "C:\dev\tmp\rotas-signed.apk"
& "$tools\zipalign.exe" -p -f 4 $unsignedApk.FullName $alignedApk
$dbgKeystore = "$env:USERPROFILE\.android\debug.keystore"
if (Test-Path $dbgKeystore) {
    & "$tools\apksigner.bat" sign --ks $dbgKeystore --ks-key-alias androiddebugkey --ks-pass pass:android --key-pass pass:android --out $signedApk $alignedApk
} else {
    $keystore = "C:\dev\android\beta-signing.jks"
    if (-not (Test-Path $keystore)) {
        & "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -v -keystore $keystore -storepass rotasbeta -keypass rotasbeta -alias rotasbeta -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Routes Planner Beta, OU=Dev, O=Arqueiro Verde, L=BR, S=SP, C=BR" | Out-Null
    }
    & "$tools\apksigner.bat" sign --ks $keystore --ks-key-alias rotasbeta --ks-pass pass:rotasbeta --key-pass pass:rotasbeta --out $signedApk $alignedApk
}

# 4. Linux (AppImage via WSL2 Ubuntu)
$linuxImg = "C:\dev\cargo-target\rotas-app-linux\app-linux.AppImage"
if (-not $PularLinux) {
    Write-Host "==> [3/3] Compilando Linux (AppImage via WSL2 Ubuntu)..."
    & (Join-Path $PSScriptRoot "build-linux.ps1")
}

# 5. Limpa pacotes antigos de build/ e copia os novos
$pastaBuild = Join-Path $raiz "build"
New-Item -ItemType Directory -Force $pastaBuild | Out-Null
Get-ChildItem $pastaBuild -File | Remove-Item -Force

Copy-Item $winSetup.FullName (Join-Path $pastaBuild "Routes-Planner-$versao$Estagio-windows-setup.exe") -Force
Copy-Item $winPortable.FullName (Join-Path $pastaBuild "Routes-Planner-$versao$Estagio-windows-portable.exe") -Force
Copy-Item $signedApk (Join-Path $pastaBuild "Routes-Planner-$versao$Estagio-android.apk") -Force
if (Test-Path $linuxImg) {
    Copy-Item $linuxImg (Join-Path $pastaBuild "Routes-Planner-$versao$Estagio-linux.AppImage") -Force
}

Write-Host "`nPacotes atualizados em $pastaBuild :"
Get-ChildItem $pastaBuild | Select-Object Name, @{Name="MB";Expression={[math]::Round($_.Length/1MB, 2)}} | Format-Table -AutoSize
Write-Host "Nota: Routes-Planner-$versao$Estagio-macos.dmg é compilado no runner macos-latest (.github/workflows/release.yml)."
