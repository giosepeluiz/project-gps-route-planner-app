# Compila o AppImage do Linux (sem linha de comando para o usuário final) usando o WSL2 Ubuntu,
# numa pasta nativa ext4 (/var/tmp/rotas-linux-build) para não misturar node_modules do Windows
# e nunca compilar dentro do Google Drive.
param(
    [string]$Origem = "C:\dev\rotas-app",
    [string]$Saida = "C:\dev\cargo-target\rotas-app-linux"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $Saida | Out-Null

$wslScript = @'
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

# 1. Dependências de sistema do Tauri 2 / AppImage no Ubuntu
if ! dpkg -s libwebkit2gtk-4.1-dev patchelf librsvg2-dev file >/dev/null 2>&1; then
  apt-get update
  apt-get install -y build-essential pkg-config curl wget file rsync \
    libssl-dev libgtk-3-dev libwebkit2gtk-4.1-dev \
    libayatana-appindicator3-dev librsvg2-dev libxdo-dev patchelf \
    squashfs-tools desktop-file-utils libfuse2t64 || \
  apt-get install -y build-essential pkg-config curl wget file rsync \
    libssl-dev libgtk-3-dev libwebkit2gtk-4.1-dev \
    libayatana-appindicator3-dev librsvg2-dev libxdo-dev patchelf \
    squashfs-tools desktop-file-utils
fi

# 2. Node.js 22 nativo do Linux (sem usar o npm.cmd do Windows em /mnt/c)
export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:$HOME/.cargo/bin"
if ! command -v node >/dev/null 2>&1; then
  curl -fsSL https://deb.nodesource.com/setup_22.x | bash -
  apt-get install -y nodejs
fi

# 3. Rust estável nativo do Linux
if [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
source "$HOME/.cargo/env"

# 4. Espelha o código de /mnt/c/dev/rotas-app para ext4 nativo
WORK="/var/tmp/rotas-linux-build"
mkdir -p "$WORK"
rsync -a --delete \
  --exclude 'node_modules' \
  --exclude 'target' \
  --exclude 'build' \
  --exclude 'app/dist' \
  --exclude 'app/src-tauri/gen/android' \
  --exclude '.git' \
  /mnt/c/dev/rotas-app/ "$WORK/"

cd "$WORK/app"
VERSAO="$(grep -m1 '^version' "$WORK/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
npm install --no-audit --no-fund
export CARGO_TARGET_DIR="/var/tmp/rotas-linux-target"
rm -rf "$CARGO_TARGET_DIR/release/bundle/appimage"
export NO_STRIP=true
export APPIMAGE_EXTRACT_AND_RUN=1
npx tauri build --ci --bundles appimage

APPIMG="$(find "$CARGO_TARGET_DIR/release/bundle/appimage" -maxdepth 1 -name "*_${VERSAO}_*.AppImage" | head -n 1)"
if [ -z "$APPIMG" ]; then
  echo "AppImage da versao $VERSAO nao encontrado!" >&2
  exit 1
fi
chmod +x "$APPIMG"
cp -f "$APPIMG" /mnt/c/dev/cargo-target/rotas-app-linux/app-linux.AppImage
echo "AppImage gerado: $APPIMG"
'@

$tempSh = "C:\dev\tmp\build-linux.sh"
New-Item -ItemType Directory -Force "C:\dev\tmp" | Out-Null
[System.IO.File]::WriteAllText($tempSh, ($wslScript -replace "`r`n", "`n"), (New-Object System.Text.UTF8Encoding($false)))

wsl -d Ubuntu --cd /tmp -- bash /mnt/c/dev/tmp/build-linux.sh
if ($LASTEXITCODE -ne 0) {
    throw "Falha ao compilar o AppImage Linux no WSL (código $LASTEXITCODE)."
}
Write-Host "Build Linux concluído em $Saida\app-linux.AppImage"
