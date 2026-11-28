# Ambiente de desenvolvimento

## O que já tem nesta máquina (atualizado em 21/11/2026)

| Ferramenta | Estado |
|---|---|
| Node | 25.9 ✔ |
| npm | 11.12 ✔ |
| Git | 2.56 ✔ |
| Java | OpenJDK 17 do sistema e, para o Android, o JDK 21 portátil em `C:\dev\jdk` |
| Rust (`rustup`, `cargo`) | 1.100 ✔ (com clippy e rustfmt) |
| Visual Studio 2022 Build Tools (C++) | ✔ |
| Android SDK / NDK | instalados só pela linha de comando em `C:\dev\android\sdk` (plataforma 35, build-tools 35.0.0, NDK 27.2.12479018) |
| GitHub CLI (`gh`) | falta (opcional) |

## Importante: não compilar dentro do Google Drive

O projeto está em `G:\My Drive\...`. O Google Drive sincroniza cada arquivo
gerado: `target/` do Cargo (milhares de arquivos, vários GB), `node_modules/` e
o Gradle do Android. No site o `npm install` já falhava ali.

Duas saídas (escolha uma):

1. **Recomendado**: o código vive no GitHub e a cópia de trabalho fica num
   disco local, por exemplo `C:\dev\rotas-app`. O Drive fica só com os
   documentos, se quiser.
2. Manter no Drive, mas com as pastas de build fora dele:

```powershell
[Environment]::SetEnvironmentVariable("CARGO_TARGET_DIR", "C:\dev\cargo-target\rotas-app", "User")
```

   e nunca rodar `npm install` nem `tauri android` dentro do Drive.

## Instalação (Windows)

```powershell
winget install --id Rustlang.Rustup -e
```

```powershell
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

O WebView2 já vem no Windows 11.

```powershell
cargo install tauri-cli --version "^2" --locked
```

### Android

Instalado sem o Android Studio, tudo fora do Drive:

- **SDK e NDK:** o *command-line tools* do Google em `C:\dev\android\sdk\cmdline-tools\latest`,
  e por ele `sdkmanager "platform-tools" "platforms;android-35" "build-tools;35.0.0" "ndk;27.2.12479018"`
  (as licenças foram aceitas uma vez, em `C:\dev\android\sdk\licenses`).
- **JDK 21:** o zip portátil do Temurin em `C:\dev\jdk\jdk-21.0.13.1+2` (o instalador do winget pedia
  administrador).
- **Alvos do Rust:** `rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`.

As variáveis valem só para o terminal em que se compila:

```powershell
$env:ANDROID_HOME = "C:\dev\android\sdk"; $env:ANDROID_SDK_ROOT = $env:ANDROID_HOME
$env:NDK_HOME = "$env:ANDROID_HOME\ndk\27.2.12479018"
$env:JAVA_HOME = "C:\dev\jdk\jdk-21.0.13.1+2"; $env:Path = "$env:JAVA_HOME\bin;$env:Path"
$env:CARGO_TARGET_DIR = "C:\dev\cargo-target\rotas-app-android"
```

```powershell
cd C:\dev\rotas-app\app; npx tauri android build --debug --target aarch64 --apk
```

O projeto do Gradle está em `app/src-tauri/gen/android` (a fonte fica no Drive; `build`, `.gradle` e
`local.properties` nunca vão para lá). A localização no celular vem do plugin oficial
`tauri-plugin-geolocation`.

### Linux (para testar o globo no WebKitGTK)

Num Ubuntu/Fedora (ou WSL2 com WSLg):

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

## Comandos do dia a dia

```powershell
cargo test -p rotas-core
```

```powershell
cd app; npm install; npm run tauri dev
```

```powershell
cd app; npm run tauri android dev
```

```powershell
cd app; npm run tauri build
```

## Gerar todos os pacotes da versão em `build/`

Lista padrão de pacotes por versão (todos **Beta** até segunda ordem, sem sufixo `teste`), limpando versões antigas de `build/`:

- `Routes-Planner-X.Y.Z-beta-linux.AppImage` (Linux — AppImage sem linha de comando, compilado via WSL2 Ubuntu)
- `Routes-Planner-X.Y.Z-beta-windows-setup.exe` (Windows — instalável NSIS)
- `Routes-Planner-X.Y.Z-beta-windows-portable.exe` (Windows — portátil, executável único)
- `Routes-Planner-X.Y.Z-beta-macos.dmg` (macOS — Universal, compilado pelo runner `macos-latest` em `.github/workflows/release.yml`)
- `Routes-Planner-X.Y.Z-beta-android.apk` (Android — APK otimizado e assinado)

Para atualizar todos os pacotes locais de uma vez:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-packages.ps1
```

## Sem instalar nada

O GitHub Actions (`.github/workflows/ci.yml` e `.github/workflows/release.yml`) já tem Rust, Node, o SDK do
Android, as bibliotecas do Linux e o Xcode do macOS nas máquinas dele. Ao enviar uma tag `vX.Y.Z`, o fluxo de
release gera os cinco pacotes acima e publica na release do GitHub.

## Chaves de serviço

O app publicado **não tem chave nenhuma e não pede chave ao usuário**. Tempos com trânsito (Google e
TomTom), sugestões de endereço, IA e envio de e-mail vêm do servidor do site
(`rotas.arqueirover.de`, na Vercel), onde as chaves ficam (`rotas-core::site_api`). Sem rede, o app
planeja sozinho, com a estimativa por distância.

Só para desenvolvimento, o motor lê, em ordem: as variáveis de ambiente (`TOMTOM_API_KEY`,
`ORS_API_KEY`, `GEMINI_API_KEY`, `GROQ_API_KEY`) e, em builds de depuração, o `dev.env` da pasta de
dados do app. Com chave local o motor usa o serviço direto; sem ela, o servidor do site.
