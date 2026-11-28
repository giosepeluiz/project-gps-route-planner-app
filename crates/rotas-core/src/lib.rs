//! Motor do Planejador de Rotas.
//!
//! Rust puro, sem dependência do Tauri: roda e é testado sozinho
//! (`cargo test -p rotas-core`). A casca (`app/src-tauri`) só expõe estas
//! funções como comandos para a interface.
//!
//! Módulos, em ordem alfabética: `ai`, `breaks`, `cache`, `coords`, `export`, `geo`,
//! `geocode`, `geometry`, `locks`, `map_urls`, `matrix`, `plan`, `planner`,
//! `resilience`, `resolve`, `route_progress`, `share_link`, `solver`, `timefmt`,
//! `trip`, `trip_track`. O que cada um porta do site está em docs/PARIDADE.md.

pub mod ai;
pub mod breaks;
pub mod cache;
pub mod coords;
pub mod export;
pub mod geo;
pub mod geocode;
pub mod geometry;
pub mod library;
pub mod locks;
pub mod map_urls;
pub mod mapimg;
pub mod matrix;
pub mod plan;
pub mod planner;
pub mod report;
pub mod resilience;
pub mod resolve;
pub mod route_progress;
pub mod share_link;
pub mod site_api;
pub mod solver;
pub mod timefmt;
pub mod trip;
pub mod trip_session;
pub mod trip_track;
pub mod updater;

/// Versão do motor (a mesma do app).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Limite de paradas numa rota (o mesmo do site).
pub const MAX_STOPS: usize = 20;

/// Limite do tempo de permanência numa parada, em minutos (12 h).
pub const MAX_DWELL_MINUTES: u32 = 720;

/// Identificação do app nas chamadas de rede (o Nominatim exige um `User-Agent` do app).
pub const USER_AGENT: &str = concat!(
    "PlanejadorDeRotas/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/giosepeluiz/project-gps-route-planner-app)"
);

/// Raízes de confiança do TLS. No Android o verificador do sistema precisa de uma ponte
/// em Java/Kotlin dentro do app; em vez disso valem as raízes da Mozilla embutidas.
/// Nos outros sistemas fica o verificador do próprio sistema.
pub fn with_tls_roots(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    #[cfg(target_os = "android")]
    {
        builder.tls_certs_only(
            webpki_root_certs::TLS_SERVER_ROOT_CERTS
                .iter()
                .filter_map(|der| reqwest::Certificate::from_der(der.as_ref()).ok()),
        )
    }
    #[cfg(not(target_os = "android"))]
    {
        builder
    }
}

/// Cliente HTTP comum a todos os serviços do motor.
pub fn http_client() -> reqwest::Client {
    with_tls_roots(reqwest::Client::builder().user_agent(USER_AGENT))
        .build()
        .unwrap_or_default()
}
