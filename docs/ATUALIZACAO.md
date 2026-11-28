# Atualização do app pelo GitHub

O app procura sozinho, ao abrir, se há uma versão nova nas releases do GitHub e avisa com as notas
do que mudou; também dá para verificar à mão em **Configurações → Atualizações → Verificar agora**
(e desligar a busca automática). No Windows e no Android a instalação é direta; no Linux e no macOS
o aviso leva à página da versão para baixar o arquivo.

## Como funciona

1. O motor (`rotas-core::updater`) consulta `GET /repos/giosepeluiz/project-gps-route-planner-app/releases/latest`.
2. Se a tag (`vX.Y.Z`) for mais nova que a versão instalada e a release tiver o arquivo da
   plataforma, a tela mostra **Nova versão X.Y.Z** com as notas.
3. **Atualizar agora** baixa o instalador (só de servidores do GitHub, com limite de tamanho),
   confere o `sha256` que o GitHub publica e o tipo do arquivo, e:
   - **Windows:** abre o instalador (NSIS) e fecha o app para ele trocar os arquivos;
   - **Android:** abre o instalador de APK do sistema. Na primeira vez o Android pede para
     permitir que o app instale; depois de permitir, é tocar em **Atualizar agora** de novo;
   - **Linux e macOS:** abre a página da release no navegador para baixar o `.AppImage` ou `.dmg`.

## Lista oficial de pacotes por versão (em `build/` e nas releases)

Todos os pacotes são **Beta** até segunda ordem (`-beta`, sem o sufixo `teste`). Nas atualizações
futuras, mantenha sempre estes cinco arquivos (excluindo das entregas locais os de versões antigas):

| Plataforma | Formato | Nome do arquivo |
|---|---|---|
| **Linux** | AppImage (sem linha de comando) | `Routes-Planner-X.Y.Z-beta-linux.AppImage` |
| **Windows (instalável)** | Instalador NSIS | `Routes-Planner-X.Y.Z-beta-windows-setup.exe` |
| **Windows (portátil)** | Executável único (sem instalação) | `Routes-Planner-X.Y.Z-beta-windows-portable.exe` |
| **macOS** | Imagem de disco Universal (Apple Silicon + Intel) | `Routes-Planner-X.Y.Z-beta-macos.dmg` |
| **Android** | APK (`arm64-v8a`) | `Routes-Planner-X.Y.Z-beta-android.apk` |

O atualizador escolhe o arquivo pelo **final do nome** (`-setup.exe`, `.apk`, `.AppImage`, `.dmg`),
por isso o executável portátil (`-portable.exe`) convive na mesma release sem conflitar com o
instalador do Windows.

## Como publicar uma versão

1. Subir a versão (`Cargo.toml` do workspace, `app/package.json`, `app/src-tauri/tauri.conf.json`) e
   escrever a seção `### X.Y.Z · título` no histórico do README (ela vira as notas da release).
2. Commit `Versão X.Y.Z: resumo` e a tag `vX.Y.Z`, e enviar os dois ao GitHub.
3. O fluxo `.github/workflows/release.yml` gera automaticamente os **cinco arquivos** acima
   (incluindo o `.dmg` Universal no runner `macos-latest`) e cria a release.
4. Para gerar localmente em `build/` os pacotes suportados na máquina Windows (Windows instalável,
   Windows portátil, Linux `.AppImage` via WSL2 Ubuntu e Android `.apk`), limpando versões antigas,
   use `scripts\build-packages.ps1`. (O `.dmg` de macOS exige SDK da Apple/Xcode e é compilado pelo
   runner `macos-latest` do GitHub Actions.)

## Pré-requisitos (a configurar quando o repositório for criado)

- O repositório (ou ao menos as releases) precisa ser **público**: o app consulta a API sem
  autenticação. Em repositório privado a busca responde 404 e o app simplesmente não acha nada.
- **Chave do Android:** o Android só aceita atualizar o app se o APK novo for assinado com a mesma
  chave do instalado. Gerar um keystore uma vez, guardá-lo fora do repositório e nos segredos do
  GitHub: `ANDROID_KEYSTORE_B64` (arquivo em base64), `ANDROID_KEYSTORE_PASSWORD` e `ANDROID_KEY_ALIAS`.
- Opcional: assinatura de código do instalador do Windows (SmartScreen) e notarização da Apple no macOS.

## Segurança

- Endereço da consulta fixo no código; download só de `github.com`, `objects.githubusercontent.com`
  e os servidores de release do GitHub (conferido depois dos redirecionamentos).
- `sha256` conferido quando o GitHub informa; começo do arquivo conferido (`MZ` no `.exe`, `PK` no
  `.apk`, `\x7fELF` no `.AppImage`).
- Windows: só abre um `.exe` que esteja na pasta de atualizações do app. Android: só um `.apk` da
  pasta de cache do app.
