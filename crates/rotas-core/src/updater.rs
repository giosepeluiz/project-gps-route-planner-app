//! Atualização do app pelas releases do GitHub: consulta a última versão, avisa (com as notas) e
//! baixa o instalador da plataforma. A instalação em si é da casca (Windows roda o instalador;
//! no Android o sistema abre o instalador de APK).
//!
//! Segurança: o endereço da consulta é fixo; o arquivo só é baixado de servidores do próprio
//! GitHub (conferido na resposta final, depois dos redirecionamentos); o tamanho tem limite; o
//! `sha256` que o GitHub publica para o arquivo é conferido; e o começo do arquivo precisa ser o
//! do tipo esperado (`MZ` no .exe, `PK` no .apk).
//!
//! Os arquivos da release seguem estes nomes (terminando assim, em qualquer versão; em beta,
//! com `-beta` antes da plataforma):
//! - `…-windows-setup.exe` (Windows instalável)
//! - `…-windows-portable.exe` (Windows portátil — não entra no instalador automático)
//! - `…-linux.AppImage` (Linux sem linha de comando)
//! - `…-macos.dmg` (macOS Universal)
//! - `…-android.apk` (Android)

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Repositório das releases (`dono/nome`).
pub const UPDATE_REPO: &str = "giosepeluiz/project-gps-route-planner-app";
const API_ORIGIN: &str = "https://api.github.com";
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
/// Instalador maior que isto é recusado.
pub const MAX_DOWNLOAD_BYTES: u64 = 300 * 1024 * 1024;
const MAX_NOTES_CHARS: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Android,
    Linux,
    MacOs,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    /// Final do nome do arquivo da release para esta plataforma (em minúsculas).
    fn suffix(self) -> &'static str {
        match self {
            Self::Windows => "-setup.exe",
            Self::Android => ".apk",
            Self::Linux => ".appimage",
            Self::MacOs => ".dmg",
        }
    }

    /// Os primeiros bytes que o arquivo precisa ter (no `.dmg`, qualquer binário que não seja HTML/XML).
    fn valid_head(self, head: &[u8]) -> bool {
        match self {
            Self::Windows => head.starts_with(b"MZ"),
            Self::Android => head.starts_with(b"PK"),
            Self::Linux => head.starts_with(b"\x7fELF"),
            Self::MacOs => !head.is_empty() && !head.starts_with(b"<"),
        }
    }
}

/// Uma versão nova disponível.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub tag: String,
    pub version: String,
    /// Notas da versão (texto da release), limitadas.
    pub notes: String,
    /// Página da release, para abrir no navegador.
    pub page_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub size: u64,
    /// `sha256` do arquivo (em hexadecimal), quando o GitHub informa.
    pub sha256: Option<String>,
}

/// `v1.2.3`, `1.2.3` ou `1.2.3-beta` → `(1, 2, 3)`. Pré-lançamento (com sufixo) não conta.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// A versão `candidate` é mais nova que `current`?
pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

/// Servidores de onde o arquivo pode vir (o GitHub redireciona os downloads para estes).
pub fn is_allowed_download_host(host: &str) -> bool {
    matches!(
        host,
        "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

/// Só letras, números, ponto, hífen e sublinhado; nunca um caminho.
pub fn safe_asset_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', '-']);
    if trimmed.is_empty() {
        "atualizacao".into()
    } else {
        trimmed.chars().take(120).collect()
    }
}

/// Resposta de `GET /repos/{repo}/releases/latest` → a atualização, se há uma versão mais nova
/// com arquivo para esta plataforma.
pub fn pick_update(release: &Value, platform: Platform, current_version: &str) -> Option<UpdateInfo> {
    if release.get("draft").and_then(Value::as_bool) == Some(true)
        || release.get("prerelease").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let tag = release.get("tag_name")?.as_str()?;
    let (major, minor, patch) = parse_version(tag)?;
    let version = format!("{major}.{minor}.{patch}");
    if !is_newer(current_version, &version) {
        return None;
    }
    let asset = release.get("assets")?.as_array()?.iter().find(|a| {
        a.get("name")
            .and_then(Value::as_str)
            .is_some_and(|n| n.to_ascii_lowercase().ends_with(platform.suffix()))
    })?;
    let asset_name = asset.get("name")?.as_str()?.to_owned();
    let asset_url = asset.get("browser_download_url")?.as_str()?.to_owned();
    let url = reqwest::Url::parse(&asset_url).ok()?;
    if url.scheme() != "https" || !url.host_str().is_some_and(is_allowed_download_host) {
        return None;
    }
    let size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
    if size == 0 || size > MAX_DOWNLOAD_BYTES {
        return None;
    }
    let sha256 = asset
        .get("digest")
        .and_then(Value::as_str)
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(str::to_ascii_lowercase)
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    let page_url = release
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or("")
        .to_owned();
    let notes: String = release
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(MAX_NOTES_CHARS)
        .collect();
    Some(UpdateInfo {
        tag: tag.to_owned(),
        version,
        notes,
        page_url,
        asset_name,
        asset_url,
        size,
        sha256,
    })
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// O arquivo baixado bate com o que se esperava (tipo e, quando há, o `sha256`)?
pub fn verify_download(
    platform: Platform,
    head: &[u8],
    sha256_hex: &str,
    expected: Option<&str>,
) -> Result<(), String> {
    if !platform.valid_head(head) {
        return Err("O arquivo baixado não é um instalador válido.".into());
    }
    if let Some(expected) = expected {
        if !expected.eq_ignore_ascii_case(sha256_hex) {
            return Err("O arquivo baixado não confere com o publicado (sha256).".into());
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct Updater {
    client: reqwest::Client,
    repo: String,
}

impl Updater {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            client,
            repo: UPDATE_REPO.to_owned(),
        }
    }

    /// Procura uma versão mais nova que `current_version`. Sem release (404) ou sem arquivo para
    /// a plataforma: `Ok(None)`. Falha de rede: erro.
    pub async fn check(
        &self,
        platform: Platform,
        current_version: &str,
    ) -> Result<Option<UpdateInfo>, String> {
        let url = format!("{API_ORIGIN}/repos/{}/releases/latest", self.repo);
        let response = self
            .client
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .timeout(CHECK_TIMEOUT)
            .send()
            .await
            .map_err(|_| "Sem conexão para procurar atualizações.".to_owned())?;
        if response.status().as_u16() == 404 {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err("O GitHub não respondeu agora.".into());
        }
        if response.content_length().is_some_and(|n| n > 2 * 1024 * 1024) {
            return Err("Resposta grande demais.".into());
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|_| "Resposta incompleta.".to_owned())?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("Resposta grande demais.".into());
        }
        let release: Value = serde_json::from_slice(&bytes).map_err(|_| "Resposta inválida.".to_owned())?;
        Ok(pick_update(&release, platform, current_version))
    }

    /// Baixa o instalador para `dir` e confere. Devolve o caminho do arquivo.
    pub async fn download(
        &self,
        platform: Platform,
        info: &UpdateInfo,
        dir: &Path,
    ) -> Result<PathBuf, String> {
        let url =
            reqwest::Url::parse(&info.asset_url).map_err(|_| "Endereço de download inválido.".to_owned())?;
        if url.scheme() != "https" || !url.host_str().is_some_and(is_allowed_download_host) {
            return Err("Endereço de download não permitido.".into());
        }
        let mut response = self
            .client
            .get(url)
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await
            .map_err(|_| "Não foi possível baixar a atualização.".to_owned())?;
        // Depois dos redirecionamentos, ainda tem de ser um servidor do GitHub.
        if response.url().scheme() != "https"
            || !response.url().host_str().is_some_and(is_allowed_download_host)
        {
            return Err("O download foi para um servidor não permitido.".into());
        }
        if !response.status().is_success() {
            return Err("O GitHub recusou o download.".into());
        }
        if response.content_length().is_some_and(|n| n > MAX_DOWNLOAD_BYTES) {
            return Err("O arquivo é grande demais.".into());
        }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // Limpa o que ficou de atualizações anteriores.
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let path = dir.join(safe_asset_name(&info.asset_name));
        let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut head: Vec<u8> = Vec::new();
        let mut total: u64 = 0;
        let outcome: Result<(), String> = async {
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| "O download foi interrompido.".to_owned())?
            {
                total += chunk.len() as u64;
                if total > MAX_DOWNLOAD_BYTES {
                    return Err("O arquivo é grande demais.".to_owned());
                }
                if head.len() < 4 {
                    head.extend(chunk.iter().take(4 - head.len()));
                }
                hasher.update(&chunk);
                std::io::Write::write_all(&mut file, &chunk).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        .await;
        drop(file);
        let result = outcome.and_then(|()| {
            if total == 0 {
                return Err("O arquivo veio vazio.".to_owned());
            }
            verify_download(
                platform,
                &head,
                &to_hex(&hasher.finalize()),
                info.sha256.as_deref(),
            )
        });
        match result {
            Ok(()) => Ok(path),
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, assets: Value) -> Value {
        json!({ "tag_name": tag, "draft": false, "prerelease": false, "html_url": "https://github.com/o/r/releases/tag/x",
                "body": "- novidade\n- outra", "assets": assets })
    }

    fn asset(name: &str, url: &str, size: u64, digest: Option<&str>) -> Value {
        let mut a = json!({ "name": name, "browser_download_url": url, "size": size });
        if let Some(d) = digest {
            a["digest"] = Value::from(d);
        }
        a
    }

    const HASH: &str = "ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12";

    #[test]
    fn le_versoes_e_compara() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version(" 0.10.0 "), Some((0, 10, 0)));
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.3-beta", "abc"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
        assert!(is_newer("0.2.0", "v0.10.0")); // compara números, não texto
        assert!(is_newer("0.2.0", "1.0.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.1", "0.2.0"));
        assert!(!is_newer("0.2.0", "lixo"));
    }

    #[test]
    fn escolhe_o_arquivo_da_plataforma_com_hash_e_notas() {
        let r = release(
            "v0.3.0",
            json!([
                asset(
                    "Routes-Planner-0.3.0-beta-windows-portable.exe",
                    "https://github.com/o/r/releases/download/v0.3.0/p.exe",
                    11_000_000,
                    None
                ),
                asset(
                    "Routes-Planner-0.3.0-beta-windows-setup.exe",
                    "https://github.com/o/r/releases/download/v0.3.0/a.exe",
                    50_000_000,
                    Some(&format!("sha256:{HASH}"))
                ),
                asset(
                    "Routes-Planner-0.3.0-beta-android.apk",
                    "https://github.com/o/r/releases/download/v0.3.0/b.apk",
                    40_000_000,
                    None
                ),
                asset(
                    "Routes-Planner-0.3.0-beta-linux.AppImage",
                    "https://github.com/o/r/releases/download/v0.3.0/c",
                    60_000_000,
                    None
                ),
                asset(
                    "Routes-Planner-0.3.0-beta-macos.dmg",
                    "https://github.com/o/r/releases/download/v0.3.0/d.dmg",
                    25_000_000,
                    None
                ),
            ]),
        );
        let win = pick_update(&r, Platform::Windows, "0.2.0").unwrap();
        assert_eq!(win.version, "0.3.0");
        assert_eq!(win.asset_name, "Routes-Planner-0.3.0-beta-windows-setup.exe");
        assert_eq!(win.sha256.as_deref(), Some(HASH));
        assert!(win.notes.contains("novidade"));
        let apk = pick_update(&r, Platform::Android, "0.2.0").unwrap();
        assert!(apk.asset_name.ends_with(".apk") && apk.sha256.is_none());
        assert!(pick_update(&r, Platform::Linux, "0.2.0")
            .unwrap()
            .asset_name
            .ends_with(".AppImage"));
        assert!(pick_update(&r, Platform::MacOs, "0.2.0")
            .unwrap()
            .asset_name
            .ends_with(".dmg"));
        // Já está na versão (ou à frente): nada.
        assert!(pick_update(&r, Platform::Windows, "0.3.0").is_none());
        assert!(pick_update(&r, Platform::Windows, "0.4.0").is_none());
    }

    #[test]
    fn recusa_release_rascunho_pre_lancamento_e_arquivo_suspeito() {
        let ok = asset("a-setup.exe", "https://github.com/o/r/a.exe", 10, None);
        let mut draft = release("v9.0.0", json!([ok.clone()]));
        draft["draft"] = Value::Bool(true);
        assert!(pick_update(&draft, Platform::Windows, "0.2.0").is_none());
        let mut pre = release("v9.0.0", json!([ok.clone()]));
        pre["prerelease"] = Value::Bool(true);
        assert!(pick_update(&pre, Platform::Windows, "0.2.0").is_none());
        // Sem arquivo da plataforma.
        assert!(pick_update(&release("v9.0.0", json!([])), Platform::Android, "0.2.0").is_none());
        // Servidor de fora, http puro, tamanho zero ou gigante.
        for bad in [
            asset("a-setup.exe", "https://exemplo.com/a.exe", 10, None),
            asset("a-setup.exe", "http://github.com/o/r/a.exe", 10, None),
            asset("a-setup.exe", "https://github.com.mal.com/a.exe", 10, None),
            asset("a-setup.exe", "https://github.com/o/r/a.exe", 0, None),
            asset(
                "a-setup.exe",
                "https://github.com/o/r/a.exe",
                MAX_DOWNLOAD_BYTES + 1,
                None,
            ),
        ] {
            assert!(pick_update(&release("v9.0.0", json!([bad])), Platform::Windows, "0.2.0").is_none());
        }
        // Hash malformado é ignorado (o arquivo ainda vale pelo tipo).
        let odd = asset(
            "a-setup.exe",
            "https://github.com/o/r/a.exe",
            10,
            Some("sha256:xyz"),
        );
        assert_eq!(
            pick_update(&release("v9.0.0", json!([odd])), Platform::Windows, "0.2.0")
                .unwrap()
                .sha256,
            None
        );
    }

    #[test]
    fn as_notas_saem_sem_controles_e_limitadas() {
        let mut r = release(
            "v9.0.0",
            json!([asset("a-setup.exe", "https://github.com/o/r/a.exe", 10, None)]),
        );
        r["body"] = Value::from(format!("ok\u{0007}\u{001b}[31m{}", "x".repeat(10_000)));
        let info = pick_update(&r, Platform::Windows, "0.2.0").unwrap();
        assert!(!info.notes.contains('\u{0007}') && !info.notes.contains('\u{001b}'));
        assert_eq!(info.notes.chars().count(), MAX_NOTES_CHARS);
    }

    #[test]
    fn hosts_e_nomes_de_arquivo() {
        assert!(is_allowed_download_host("github.com"));
        assert!(is_allowed_download_host("objects.githubusercontent.com"));
        assert!(!is_allowed_download_host("evil.com"));
        assert!(!is_allowed_download_host("github.com.evil.com"));
        assert_eq!(safe_asset_name("../../Windows/x.exe"), "Windows-x.exe");
        assert_eq!(
            safe_asset_name("Routes Planner 0.3.0.exe"),
            "Routes-Planner-0.3.0.exe"
        );
        assert_eq!(safe_asset_name("..."), "atualizacao");
        assert!(safe_asset_name(&"a".repeat(500)).len() <= 120);
    }

    #[test]
    fn confere_tipo_e_hash_do_arquivo() {
        assert!(verify_download(Platform::Windows, b"MZ\x90\x00", HASH, Some(HASH)).is_ok());
        assert!(verify_download(Platform::Windows, b"MZ\x90\x00", HASH, Some(&HASH.to_uppercase())).is_ok());
        assert!(verify_download(Platform::Windows, b"MZ\x90\x00", HASH, None).is_ok());
        assert!(verify_download(Platform::Android, b"PK\x03\x04", HASH, None).is_ok());
        assert!(verify_download(Platform::Linux, b"\x7fELF", HASH, None).is_ok());
        assert!(verify_download(Platform::MacOs, b"\x78\x01\x73\x0d", HASH, Some(HASH)).is_ok());
        // Página de erro ou outro tipo no lugar do instalador.
        assert!(verify_download(Platform::Windows, b"<htm", HASH, None).is_err());
        assert!(verify_download(Platform::MacOs, b"<htm", HASH, None).is_err());
        assert!(verify_download(Platform::Android, b"MZ\x90\x00", HASH, None).is_err());
        // Hash diferente.
        assert!(verify_download(Platform::Windows, b"MZ\x90\x00", HASH, Some(&"0".repeat(64))).is_err());
    }

    #[test]
    fn sha256_conhecido() {
        let mut h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            to_hex(&h.finalize()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[tokio::test]
    async fn download_recusa_endereco_de_fora_sem_rede() {
        let updater = Updater::new(reqwest::Client::new());
        let info = UpdateInfo {
            tag: "v9.0.0".into(),
            version: "9.0.0".into(),
            notes: String::new(),
            page_url: String::new(),
            asset_name: "a-setup.exe".into(),
            asset_url: "https://exemplo.com/a-setup.exe".into(),
            size: 10,
            sha256: None,
        };
        let dir = std::env::temp_dir().join("rotas-updater-teste");
        assert!(updater.download(Platform::Windows, &info, &dir).await.is_err());
    }
}
