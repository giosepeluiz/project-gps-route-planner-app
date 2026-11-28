//! Estado do motor dentro do app: monta os serviços do `rotas-core` uma vez, na
//! abertura, e os comandos só repassam os pedidos.
//!
//! Chaves de serviço: nenhuma vai empacotada. Em desenvolvimento, saem das
//! variáveis de ambiente `TOMTOM_API_KEY`, `ORS_API_KEY`, `GEMINI_API_KEY` e
//! `GROQ_API_KEY`; depois, do cofre do sistema e da ponte do site (docs/PLANO.md, seção 4).
//! Sem nenhuma, o app funciona com Nominatim e estimativa por distância.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rotas_core::ai::{AiProvider, AiService, Gemini, Groq};
use rotas_core::cache::{Cache, MemoryCache, SqliteCache};
use rotas_core::geocode::{GeocodeProvider, Geocoder, Nominatim, TomTomGeocoder, TomTomSuggest};
use rotas_core::geometry::{ChainGeometry, GeometryService, NoGeometry, OsrmDemoGeometry, TomTomGeometry};
use rotas_core::matrix::{MatrixProvider, MatrixService, OrsMatrix, TomTomMatrix};
use rotas_core::planner::Planner;
use rotas_core::resolve::{HttpFetcher, Resolver};
use rotas_core::site_api::SiteApi;
use rotas_core::trip::TripSummary;
use rotas_core::trip_session::TripSession;
use rotas_core::trip_track::TripTrack;
use rotas_core::updater::Updater;
use serde::Serialize;

pub struct Engine {
    pub planner: Planner,
    pub geocoder: Arc<Geocoder>,
    pub resolver: Resolver,
    pub suggest: Option<TomTomSuggest>,
    pub ai: AiService,
    pub status: ServiceStatus,
    /// Viagem em andamento (uma por vez).
    pub trip: Mutex<Option<TripSession>>,
    /// A última viagem encerrada (o percurso e o resumo), para montar o relatório depois.
    pub last_trip: Mutex<Option<(TripTrack, TripSummary)>>,
    /// O servidor do site: sugestões de endereço e envio do relatório (as chaves ficam lá).
    pub site: SiteApi,
    /// Atualização do app pelas releases do GitHub.
    pub updater: Updater,
}

/// Quais serviços estão ligados (tela Sobre).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    pub tomtom: bool,
    pub openrouteservice: bool,
    pub gemini: bool,
    pub groq: bool,
    pub nominatim: bool,
    pub engine_version: &'static str,
}

/// Chaves de serviço só para desenvolvimento: as variáveis de ambiente e, em builds de
/// desenvolvimento, o `dev.env` da pasta de dados. O app publicado não tem chave nenhuma nem pede
/// ao usuário: tempos com trânsito, sugestões de endereço, IA e e-mail vêm do servidor do site
/// (`rotas-core::site_api`), onde as chaves ficam.
struct DevEnv(HashMap<String, String>);

fn parse_env(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (name, value) = line.split_once('=')?;
            let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
            Some((name.trim().to_owned(), value.to_owned()))
        })
        .collect()
}

impl DevEnv {
    fn load(dir: Option<&Path>) -> Self {
        let read = |name: &str| dir.and_then(|d| std::fs::read_to_string(d.join(name)).ok());
        let map = cfg!(debug_assertions)
            .then(|| read("dev.env"))
            .flatten()
            .map(|t| parse_env(&t))
            .unwrap_or_default();
        Self(map)
    }

    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name)
            .ok()
            .or_else(|| self.0.get(name).cloned())
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    }
}

impl Engine {
    /// `data_dir`: onde fica o cache em disco (SQLite). Se não abrir, usa memória.
    pub fn new(data_dir: Option<&Path>) -> Self {
        let keys = DevEnv::load(data_dir);
        let client = rotas_core::http_client();
        let cache: Arc<dyn Cache> = data_dir
            .and_then(|dir| {
                std::fs::create_dir_all(dir)
                    .ok()
                    .map(|()| dir.join("cache.sqlite"))
            })
            .and_then(|path| SqliteCache::open(&path).ok())
            .map(|c| Arc::new(c) as Arc<dyn Cache>)
            .unwrap_or_else(|| Arc::new(MemoryCache::new(500)));

        let tomtom = keys.get("TOMTOM_API_KEY");
        let ors = keys.get("ORS_API_KEY");
        let gemini = keys.get("GEMINI_API_KEY");
        let groq = keys.get("GROQ_API_KEY");

        let mut matrix_providers: Vec<Arc<dyn MatrixProvider>> = Vec::new();
        if let Some(key) = &tomtom {
            matrix_providers.push(Arc::new(TomTomMatrix::new(key.clone(), client.clone())));
        }
        if let Some(key) = &ors {
            matrix_providers.push(Arc::new(OrsMatrix::new(key.clone(), client.clone())));
        }
        let matrix = Arc::new(MatrixService::new(matrix_providers, cache.clone()));

        let geometry: Arc<dyn GeometryService> = match &tomtom {
            Some(key) => Arc::new(ChainGeometry(vec![Arc::new(TomTomGeometry::new(
                key.clone(),
                client.clone(),
                cache.clone(),
            ))])),
            // Sem chave, só em builds de desenvolvimento: o servidor demo do OSRM (a política
            // dele não permite produção). No app publicado, sem chave não há traçado pelas ruas.
            None if cfg!(debug_assertions) => Arc::new(ChainGeometry(vec![Arc::new(OsrmDemoGeometry::new(
                client.clone(),
                cache.clone(),
            ))])),
            None => Arc::new(NoGeometry),
        };

        let mut geo_providers: Vec<Arc<dyn GeocodeProvider>> =
            vec![Arc::new(Nominatim::new(rotas_core::USER_AGENT, client.clone()))];
        if let Some(key) = &tomtom {
            geo_providers.push(Arc::new(TomTomGeocoder::new(key.clone(), client.clone())));
        }
        let geocoder = Arc::new(Geocoder::new(geo_providers, cache.clone()));

        let fetcher = HttpFetcher::new().map(Arc::new);
        let resolver = Resolver::new(
            geocoder.clone(),
            cache.clone(),
            fetcher.unwrap_or_else(|_| Arc::new(HttpFetcher::new().expect("cliente HTTP"))),
        );

        let mut ai_providers: Vec<Arc<dyn AiProvider>> = Vec::new();
        if let Some(key) = &gemini {
            let model = keys
                .get("GEMINI_MODEL")
                .unwrap_or_else(|| "gemini-3.5-flash-lite".into());
            ai_providers.push(Arc::new(Gemini::new(key.clone(), model, client.clone())));
        }
        if let Some(key) = &groq {
            let model = keys
                .get("GROQ_MODEL")
                .unwrap_or_else(|| "openai/gpt-oss-120b".into());
            ai_providers.push(Arc::new(Groq::new(key.clone(), model, client.clone())));
        }

        Self {
            planner: Planner::new(matrix, geometry),
            geocoder,
            resolver,
            suggest: tomtom
                .as_ref()
                .map(|key| TomTomSuggest::new(key.clone(), client.clone(), cache.clone())),
            ai: AiService::new(ai_providers),
            trip: Mutex::new(None),
            last_trip: Mutex::new(None),
            site: SiteApi::new(client.clone()),
            updater: Updater::new(client.clone()),
            status: ServiceStatus {
                tomtom: tomtom.is_some(),
                openrouteservice: ors.is_some(),
                gemini: gemini.is_some(),
                groq: groq.is_some(),
                nominatim: true,
                engine_version: rotas_core::VERSION,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_env;

    #[test]
    fn le_linhas_nome_valor_com_comentarios_e_aspas() {
        let env = parse_env("# chaves\n\nTOMTOM_API_KEY = abc123\nGROQ_API_KEY=\"xyz\"\nSEM_IGUAL\nVAZIA=\n");
        assert_eq!(env.get("TOMTOM_API_KEY").map(String::as_str), Some("abc123"));
        assert_eq!(env.get("GROQ_API_KEY").map(String::as_str), Some("xyz"));
        assert_eq!(env.get("VAZIA").map(String::as_str), Some(""));
        assert!(!env.contains_key("SEM_IGUAL"));
    }

    /// Teste ao vivo das IAs (gasta cota). Rode com: cargo test -p rotas-app ia_ao_vivo -- --ignored --nocapture
    #[test]
    #[ignore]
    fn ia_ao_vivo() {
        use rotas_core::ai::{parse_places, review_route, ReviewInput};
        let dir = std::env::var("APPDATA")
            .map(|a| std::path::PathBuf::from(a).join("de.arqueirover.rotas"))
            .unwrap();
        let engine = super::Engine::new(Some(&dir));
        tauri::async_runtime::block_on(async {
            let parsed = parse_places(&engine.ai, "farmácia perto do Colombo e depois Belém").await;
            println!("FRASE: {:?}", parsed.map(|r| (r.data, r.provider)));

            let input = ReviewInput {
                labels: ["Casa", "Mercado", "Escola", "Padaria", "Casa"]
                    .map(String::from)
                    .to_vec(),
                leg_minutes: vec![12, 25, 4, 18],
                round_trip: true,
                locked_count: 0,
                stop_count: Some(3),
                exact: true,
                language: "português do Brasil".into(),
            };
            let review = review_route(&engine.ai, &input).await;
            println!("REVISÃO: {:?}", review.map(|r| (r.data, r.provider)));
        });
    }
}
