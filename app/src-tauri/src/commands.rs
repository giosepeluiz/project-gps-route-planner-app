//! Comandos expostos à interface. Só validam a entrada e repassam ao motor
//! (`rotas-core`); a lógica fica lá.

use rotas_core::coords::{parse_coordinates, LatLng};
use rotas_core::export::{self, NavigationApp, GOOGLE_WAYPOINTS_DESKTOP, GOOGLE_WAYPOINTS_MOBILE};
use rotas_core::geocode::{BBox, Labeled, Suggestion};
use rotas_core::map_urls::{is_map_url, to_url};
use rotas_core::planner::{PlanError, PlanRequest, PlanResponse};
use rotas_core::report::{self, ReportDoc};
use rotas_core::site_api::{is_plausible_email, ReportOutcome, SitePlanError};
use rotas_core::solver::{self, RouteProblem, RouteSolution, SolveOptions};
use rotas_core::trip::{Fix, TripSummary};
use rotas_core::trip_session::{TripLeg, TripSession, TripSetup, TripUpdate};
use rotas_core::trip_track::{is_trivial_trip, trip_report_of, PlannedLeg, ReportExtra};
use rotas_core::updater::{Platform, UpdateInfo};
use rotas_core::MAX_STOPS;
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::engine::{Engine, ServiceStatus};

/// Erro para a interface: um tipo para decidir a mensagem e um texto para o registro.
#[derive(Debug, Serialize)]
pub struct CommandError {
    /// `noRoute`, `invalid` ou `failed`.
    pub kind: &'static str,
    pub message: String,
}

impl From<PlanError> for CommandError {
    fn from(e: PlanError) -> Self {
        let kind = match e {
            PlanError::NoRoute(_) => "noRoute",
            PlanError::Invalid(_) => "invalid",
            PlanError::Failed(_) => "failed",
        };
        Self {
            kind,
            message: e.to_string(),
        }
    }
}

/// Versão do motor, para a tela Sobre.
#[tauri::command]
pub fn engine_version() -> &'static str {
    rotas_core::VERSION
}

/// Quais serviços estão ligados.
#[tauri::command]
pub fn service_status(engine: State<'_, Engine>) -> ServiceStatus {
    engine.status.clone()
}

/// Melhor ordem das paradas sobre uma matriz de tempos já pronta.
/// Tudo é conferido antes: um índice fora da matriz faria o motor parar.
#[tauri::command]
pub fn solve_order(problem: RouteProblem) -> Result<RouteSolution, String> {
    validate(&problem)?;
    Ok(solver::solve_route(&problem, &SolveOptions::default()))
}

fn validate(p: &RouteProblem) -> Result<(), String> {
    let size = p.matrix.len();
    if size == 0 || p.matrix.iter().any(|row| row.len() != size) {
        return Err("matriz inválida".into());
    }
    if p.matrix.iter().flatten().any(|v| !v.is_finite() || *v < 0.0) {
        return Err("tempo inválido na matriz".into());
    }
    if p.stops.len() > MAX_STOPS {
        return Err(format!("limite de {MAX_STOPS} paradas"));
    }
    let in_range = |i: usize| i < size;
    if !in_range(p.start) || !p.end.is_none_or(in_range) || !p.stops.iter().all(|&s| in_range(s)) {
        return Err("índice fora da matriz".into());
    }
    Ok(())
}

/// Planejamento completo: matriz, ordem, horários e traçado.
#[tauri::command]
pub async fn plan_route(
    engine: State<'_, Engine>,
    request: PlanRequest,
) -> Result<PlanResponse, CommandError> {
    // Sem chave de tempos no app, o servidor do site calcula (trânsito do Google/TomTom e o
    // traçado pelas ruas): as chaves ficam lá, nunca no app. Se ele não responder, o app planeja
    // sozinho, com a estimativa por distância.
    if !(engine.status.tomtom || engine.status.openrouteservice) {
        match engine.site.plan(&request).await {
            Ok(plan) => return Ok(plan),
            Err(SitePlanError::NoRoute(n)) => return Err(PlanError::NoRoute(n).into()),
            Err(SitePlanError::Unavailable) => {}
        }
    }
    Ok(engine.planner.plan_route(&request).await?)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceHit {
    pub lat: f64,
    pub lng: f64,
    pub label: Option<String>,
    /// `coords`, `link` ou `address`.
    pub source: &'static str,
}

/// Transforma o que a pessoa digitou (coordenadas, link ou endereço) num lugar.
/// Coordenadas e links são lidos aqui; só o texto de endereço vai para a busca.
#[tauri::command]
pub async fn resolve_place(
    engine: State<'_, Engine>,
    text: String,
    bbox: Option<BBox>,
) -> Result<Option<PlaceHit>, CommandError> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Ok(None);
    }
    if let Some(found) = engine.resolver.resolve_input(&text).await {
        let source = if parse_coordinates(&text).is_some() {
            "coords"
        } else {
            "link"
        };
        return Ok(Some(PlaceHit {
            lat: found.lat,
            lng: found.lng,
            label: found.label,
            source,
        }));
    }
    // Um link de mapa que não deu para ler não vai para a busca de endereços.
    if to_url(&text).is_some_and(|u| is_map_url(&u)) {
        return Ok(None);
    }
    Ok(engine.geocoder.search(&text, bbox).await.map(|g| PlaceHit {
        lat: g.lat,
        lng: g.lng,
        label: Some(g.label),
        source: "address",
    }))
}

/// Endereço de um ponto do mapa.
#[tauri::command]
pub async fn reverse_place(
    engine: State<'_, Engine>,
    lat: f64,
    lng: f64,
) -> Result<Option<Labeled>, CommandError> {
    Ok(engine.geocoder.reverse(LatLng::new(lat, lng)).await)
}

/// Nome da zona (bairro ou freguesia, e cidade) de um ponto.
#[tauri::command]
pub async fn area_label(
    engine: State<'_, Engine>,
    lat: f64,
    lng: f64,
) -> Result<Option<Labeled>, CommandError> {
    Ok(engine.geocoder.area(LatLng::new(lat, lng)).await)
}

/// Sugestões enquanto a pessoa digita: com a chave da própria pessoa, direto na TomTom; sem
/// chave, pelo servidor do site (que tem a chave dele).
#[tauri::command]
pub async fn suggest_places(
    engine: State<'_, Engine>,
    query: String,
    near: Option<LatLng>,
) -> Result<Vec<Suggestion>, CommandError> {
    Ok(match &engine.suggest {
        Some(s) => s.suggest(&query, near).await,
        None => engine.site.suggest(&query, near).await,
    })
}

/// Links "Abrir no Google Maps" para a sequência de pontos.
#[tauri::command]
pub fn google_maps_links(points: Vec<LatLng>, mobile: bool) -> Vec<String> {
    let max = if mobile {
        GOOGLE_WAYPOINTS_MOBILE
    } else {
        GOOGLE_WAYPOINTS_DESKTOP
    };
    export::google_maps_links(&points, max)
}

/// Navegação até um ponto no Google Maps, Waze e Apple Maps.
#[tauri::command]
pub fn navigation_links(lat: f64, lng: f64) -> Vec<NavigationApp> {
    export::navigation_links(LatLng::new(lat, lng))
}

/// Endereços recebidos pela linha de comando ou por segunda instância antes da tela montar.
pub struct PendingUrls(pub std::sync::Mutex<Vec<String>>);

/// Entrega e limpa os links pendentes de abertura inicial.
#[tauri::command]
pub fn take_pending_urls(pending: State<'_, PendingUrls>) -> Vec<String> {
    pending
        .0
        .lock()
        .map(|mut urls| std::mem::take(&mut *urls))
        .unwrap_or_default()
}

/// Lê o link compartilhável da rota (caminho `/r/…` ou parâmetros `?s=…`).
#[tauri::command]
pub fn parse_shared_route(pathname: String, search: String) -> Option<rotas_core::share_link::SharedRoute> {
    rotas_core::share_link::parse_shared_route(&pathname, &search)
}

/// Lê o link compartilhável a partir da URL inteira (`rotas.arqueirover.de`, `rotas://` ou `routes://`).
#[tauri::command]
pub fn parse_shared_url(url: String) -> Option<rotas_core::share_link::SharedRoute> {
    rotas_core::share_link::parse_shared_url(&url)
}

/// Monta o link da rota no formato de caminho, para copiar e compartilhar.
#[tauri::command]
pub fn shared_route_path(route: rotas_core::share_link::SharedRoute) -> String {
    rotas_core::share_link::shared_path(&route)
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewArgs {
    pub labels: Vec<String>,
    pub leg_minutes: Vec<i64>,
    pub round_trip: bool,
    pub locked_count: usize,
    pub stop_count: Option<usize>,
    pub exact: bool,
    /// Nome do idioma da interface ("português do Brasil", "British English"…).
    pub language: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewOutcome {
    pub tier: rotas_core::ai::AiTier,
    pub provider: Option<String>,
    pub review: Option<rotas_core::ai::ReviewResult>,
}

/// Comentário da IA sobre a ordem. Sem IA ligada ou sem resposta, devolve o
/// selo "local": a tela nunca espera a IA.
#[tauri::command]
pub async fn ai_review(engine: State<'_, Engine>, args: ReviewArgs) -> Result<ReviewOutcome, CommandError> {
    let input = rotas_core::ai::ReviewInput {
        labels: args.labels,
        leg_minutes: args.leg_minutes,
        round_trip: args.round_trip,
        locked_count: args.locked_count,
        stop_count: args.stop_count,
        exact: args.exact,
        language: args.language,
    };
    // Sem chave de IA no app, o comentário vem do servidor do site.
    if !(engine.status.gemini || engine.status.groq) {
        return Ok(match engine.site.ai_review(&input).await {
            Some((tier, review)) => ReviewOutcome {
                tier,
                provider: Some("site".into()),
                review: Some(review),
            },
            None => ReviewOutcome {
                tier: rotas_core::ai::AiTier::Local,
                provider: None,
                review: None,
            },
        });
    }
    Ok(match rotas_core::ai::review_route(&engine.ai, &input).await {
        Some(r) => ReviewOutcome {
            tier: r.tier,
            provider: Some(r.provider),
            review: Some(r.data),
        },
        None => ReviewOutcome {
            tier: rotas_core::ai::AiTier::Local,
            provider: None,
            review: None,
        },
    })
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderArgs {
    pub stop_ids: Vec<String>,
    pub locks: rotas_core::locks::Locks,
    pub breaks: Vec<rotas_core::breaks::RestBreak>,
    pub from: usize,
    pub to: usize,
    pub has_final: bool,
}

/// Arrastar uma linha da lista (parada ou pausa). O erro é `adjacent` (duas
/// pausas juntas) ou `edge` (pausa depois da última parada de uma rota sem fim).
#[tauri::command]
pub fn reorder_rows(args: ReorderArgs) -> Result<rotas_core::breaks::Reordered, String> {
    use rotas_core::breaks::{reorder, MoveFailure};
    reorder(
        &args.stop_ids,
        &args.locks,
        &args.breaks,
        args.from,
        args.to,
        args.has_final,
    )
    .map_err(|e| {
        match e {
            MoveFailure::Adjacent => "adjacent",
            MoveFailure::Edge => "edge",
        }
        .to_owned()
    })
}

/// Pausas válidas para a rota atual. `removed_index`: a parada que acabou de
/// sair (as pausas depois dela sobem um trecho).
#[tauri::command]
pub fn normalize_breaks(
    breaks: Vec<rotas_core::breaks::RestBreak>,
    stop_count: usize,
    has_final: bool,
    removed_index: Option<usize>,
) -> Vec<rotas_core::breaks::RestBreak> {
    use rotas_core::breaks::{normalize_breaks, shift_breaks_after_removal};
    let shifted = match removed_index {
        Some(i) => shift_breaks_after_removal(&breaks, i),
        None => breaks,
    };
    normalize_breaks(&shifted, stop_count, has_final)
}

#[derive(Debug, Serialize)]
pub struct ParseOutcome {
    pub tier: rotas_core::ai::AiTier,
    pub places: Vec<String>,
}

/// Frase livre → lista de buscas de lugares (lista vazia e selo "local" sem IA).
#[tauri::command]
pub async fn ai_parse_places(engine: State<'_, Engine>, text: String) -> Result<ParseOutcome, CommandError> {
    if !(engine.status.gemini || engine.status.groq) {
        return Ok(match engine.site.ai_parse(&text).await {
            Some((tier, places)) => ParseOutcome { tier, places },
            None => ParseOutcome {
                tier: rotas_core::ai::AiTier::Local,
                places: Vec::new(),
            },
        });
    }
    Ok(match rotas_core::ai::parse_places(&engine.ai, &text).await {
        Some(r) => ParseOutcome {
            tier: r.tier,
            places: r.data,
        },
        None => ParseOutcome {
            tier: rotas_core::ai::AiTier::Local,
            places: Vec::new(),
        },
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JudgementDto {
    pub faster: bool,
    pub diff_seconds: f64,
}

/// A sugestão da IA só vale se, pelos tempos reais, for mais rápida que a ordem atual.
#[tauri::command]
pub fn judge_suggestion(current_seconds: f64, suggested_seconds: f64) -> JudgementDto {
    let j = rotas_core::ai::judge_suggestion(current_seconds, suggested_seconds);
    JudgementDto {
        faster: j.faster,
        diff_seconds: j.diff_seconds,
    }
}

/// Travas que fixam cada parada na posição da ordem sugerida pela IA.
#[tauri::command]
pub fn locks_from_suggestion(
    stop_ids: Vec<String>,
    suggested_stops: Vec<usize>,
) -> Option<rotas_core::locks::Locks> {
    rotas_core::ai::locks_from_suggestion(&stop_ids, &suggested_stops)
}

// ---------- Viagem ----------

fn trip_error(message: impl Into<String>) -> CommandError {
    CommandError {
        kind: "invalid",
        message: message.into(),
    }
}

/// Começa a acompanhar a viagem (substitui a anterior, se houver).
#[tauri::command]
pub fn trip_start(engine: State<'_, Engine>, setup: TripSetup) -> Result<(), CommandError> {
    if setup.stops.len() > MAX_STOPS {
        return Err(trip_error("Paradas demais."));
    }
    let session = TripSession::new(setup).map_err(trip_error)?;
    *engine
        .trip
        .lock()
        .map_err(|_| trip_error("Estado da viagem indisponível."))? = Some(session);
    Ok(())
}

fn with_trip<T>(
    engine: &Engine,
    run: impl FnOnce(&mut TripSession) -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    let mut guard = engine
        .trip
        .lock()
        .map_err(|_| trip_error("Estado da viagem indisponível."))?;
    match guard.as_mut() {
        Some(session) => run(session),
        None => Err(trip_error("Não há viagem em andamento.")),
    }
}

/// Uma leitura do GPS: devolve o que a tela mostra.
#[tauri::command]
pub fn trip_fix(engine: State<'_, Engine>, fix: Fix) -> Result<TripUpdate, CommandError> {
    if !fix.lat.is_finite()
        || !fix.lng.is_finite()
        || !(-90.0..=90.0).contains(&fix.lat)
        || !(-180.0..=180.0).contains(&fix.lng)
    {
        return Err(trip_error("Posição inválida."));
    }
    let fix = Fix {
        accuracy: if fix.accuracy.is_finite() && fix.accuracy >= 0.0 {
            fix.accuracy
        } else {
            50.0
        },
        ..fix
    };
    with_trip(&engine, |s| Ok(s.update(fix)))
}

/// Nova rota para o que falta (depois de um desvio).
#[tauri::command]
pub fn trip_set_route(engine: State<'_, Engine>, legs: Vec<TripLeg>) -> Result<(), CommandError> {
    with_trip(&engine, |s| s.set_route(legs).map_err(trip_error))
}

/// A pessoa concluiu, excluiu, incluiu ou moveu paradas no meio da viagem: troca o que falta.
/// `done_ids` são as paradas que ela marcou como concluídas (contam nas estatísticas).
/// Devolve os ids que faltam, na ordem, para a tela conferir.
#[tauri::command]
pub fn trip_replace(
    engine: State<'_, Engine>,
    stops: Vec<rotas_core::plan::Place>,
    final_place: Option<rotas_core::plan::Place>,
    legs: Vec<TripLeg>,
    done_ids: Vec<String>,
) -> Result<Vec<String>, CommandError> {
    if stops.len() > MAX_STOPS {
        return Err(trip_error("Paradas demais."));
    }
    with_trip(&engine, |s| {
        s.replace_pending(stops, final_place, legs, &done_ids)
            .map_err(trip_error)?;
        Ok(s.pending_ids())
    })
}

#[tauri::command]
pub fn trip_pause(engine: State<'_, Engine>, at: i64) -> Result<(), CommandError> {
    with_trip(&engine, |s| {
        s.pause(at);
        Ok(())
    })
}

#[tauri::command]
pub fn trip_resume(engine: State<'_, Engine>, at: i64) -> Result<(), CommandError> {
    with_trip(&engine, |s| {
        s.resume(at);
        Ok(())
    })
}

/// Resposta a "Seguindo para a próxima parada?".
#[tauri::command]
pub fn trip_answer_leave(engine: State<'_, Engine>, yes: bool, at: i64) -> Result<(), CommandError> {
    with_trip(&engine, |s| {
        s.answer_leave(yes, at);
        Ok(())
    })
}

/// Encerra a viagem e devolve as estatísticas.
#[tauri::command]
pub fn trip_finish(engine: State<'_, Engine>, at: i64) -> Result<TripSummary, CommandError> {
    let (summary, track) = with_trip(&engine, |s| Ok((s.summary_or_finish(at), s.track().clone())))?;
    // O relatório da viagem é montado depois, com o percurso e o resumo guardados aqui.
    if let Ok(mut last) = engine.last_trip.lock() {
        *last = Some((track, summary.clone()));
    }
    *engine
        .trip
        .lock()
        .map_err(|_| trip_error("Estado da viagem indisponível."))? = None;
    Ok(summary)
}

// ---------- Atualização pelo GitHub ----------

/// Procura uma versão mais nova nas releases do GitHub. `None` = está em dia.
#[tauri::command]
pub async fn check_update(engine: State<'_, Engine>) -> Result<Option<UpdateInfo>, CommandError> {
    engine
        .updater
        .check(Platform::current(), rotas_core::VERSION)
        .await
        .map_err(|message| CommandError {
            kind: "failed",
            message,
        })
}

/// Pasta (do app) onde o instalador baixado fica.
fn update_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, CommandError> {
    app.path()
        .app_cache_dir()
        .map(|d| d.join("atualizacoes"))
        .map_err(|e| CommandError {
            kind: "failed",
            message: e.to_string(),
        })
}

/// Baixa e confere o instalador (só de servidores do GitHub). Devolve o caminho do arquivo.
#[tauri::command]
pub async fn download_update(
    app: tauri::AppHandle,
    engine: State<'_, Engine>,
    info: UpdateInfo,
) -> Result<String, CommandError> {
    let dir = update_dir(&app)?;
    let path = engine
        .updater
        .download(Platform::current(), &info, &dir)
        .await
        .map_err(|message| CommandError {
            kind: "failed",
            message,
        })?;
    Ok(path.to_string_lossy().into_owned())
}

/// Windows: abre o instalador baixado e fecha o app para ele poder trocar os arquivos.
#[tauri::command]
pub fn launch_installer(app: tauri::AppHandle, path: String) -> Result<(), CommandError> {
    if Platform::current() != Platform::Windows {
        return Err(CommandError {
            kind: "invalid",
            message: "Só no Windows.".into(),
        });
    }
    let dir = update_dir(&app)?.canonicalize().map_err(|e| CommandError {
        kind: "failed",
        message: e.to_string(),
    })?;
    let file = std::path::Path::new(&path)
        .canonicalize()
        .map_err(|e| CommandError {
            kind: "failed",
            message: e.to_string(),
        })?;
    let is_exe = file
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !file.starts_with(&dir) || !is_exe {
        return Err(CommandError {
            kind: "invalid",
            message: "Arquivo fora da pasta de atualizações.".into(),
        });
    }
    std::process::Command::new(&file)
        .spawn()
        .map_err(|e| CommandError {
            kind: "failed",
            message: e.to_string(),
        })?;
    app.exit(0);
    Ok(())
}

// ---------- Estatísticas anônimas da viagem (só com o consentimento da pessoa) ----------

/// O que a tela sabe e o motor não: as escolhas da interface, o previsto por trecho e o aparelho.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportInput {
    pub extra: ReportExtra,
    pub planned: Vec<PlannedLeg>,
    /// Dados técnicos do aparelho (modelo, tela…), já limpos pela tela; o servidor confere de novo.
    pub device: serde_json::Value,
    pub locale: String,
    pub app_version: String,
}

/// O servidor só aceita relatórios de até 16 000 bytes.
const MAX_REPORT_BYTES: usize = 16_000;

/// Monta o relatório anônimo da última viagem encerrada. `trivial` = viagem pequena demais.
#[tauri::command]
pub fn trip_report(engine: State<'_, Engine>, input: ReportInput) -> Result<serde_json::Value, CommandError> {
    let guard = engine
        .last_trip
        .lock()
        .map_err(|_| trip_error("Estado da viagem indisponível."))?;
    let Some((track, summary)) = guard.as_ref() else {
        return Err(trip_error("Não há viagem encerrada."));
    };
    let finished = summary.arrived_at;
    let trip = trip_report_of(track, summary, &input.planned, &input.extra, finished);
    if is_trivial_trip(&trip) {
        return Err(CommandError {
            kind: "trivial",
            message: "Viagem pequena demais para estatísticas.".into(),
        });
    }
    let report = serde_json::json!({
        "appVersion": input.app_version,
        "locale": input.locale,
        "trip": trip,
        "device": input.device,
    });
    if report.to_string().len() > MAX_REPORT_BYTES {
        return Err(trip_error("Relatório grande demais."));
    }
    Ok(report)
}

/// O servidor tem o envio de estatísticas ligado?
#[tauri::command]
pub async fn trip_report_available(engine: State<'_, Engine>) -> Result<bool, CommandError> {
    Ok(engine.site.report_available().await)
}

/// Envia o relatório que a pessoa viu e aceitou, com cópia por e-mail se ela pediu.
#[tauri::command]
pub async fn send_trip_report(
    engine: State<'_, Engine>,
    report: serde_json::Value,
    copy_to: Option<String>,
) -> Result<ReportOutcome, CommandError> {
    if !report.is_object() || report.to_string().len() > MAX_REPORT_BYTES {
        return Err(trip_error("Relatório inválido."));
    }
    if copy_to
        .as_deref()
        .is_some_and(|c| !c.trim().is_empty() && !is_plausible_email(c))
    {
        return Err(trip_error("E-mail inválido."));
    }
    Ok(engine.site.send_report(&report, copy_to.as_deref()).await)
}

// ---------- Relatórios em PDF ----------

/// Nome de arquivo seguro: só letras, números, espaço, hífen e sublinhado.
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('-');
    let short: String = trimmed.chars().take(80).collect();
    if short.is_empty() {
        "relatorio".into()
    } else {
        short
    }
}

/// O PDF gerado: onde ficou guardado e o conteúdo (a interface usa para compartilhar, no celular).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedReport {
    pub path: String,
    pub pdf_base64: String,
}

/// Gera o PDF do relatório, guarda em Documentos/Routes Planner e abre no leitor de PDF do sistema.
#[tauri::command]
pub fn save_report(
    app: tauri::AppHandle,
    doc: ReportDoc,
    file_name: String,
) -> Result<SavedReport, CommandError> {
    let bytes = report::build_pdf(&doc).map_err(|message| CommandError {
        kind: "invalid",
        message,
    })?;
    let base = app
        .path()
        .document_dir()
        .or_else(|_| app.path().download_dir())
        .map_err(|e| CommandError {
            kind: "failed",
            message: e.to_string(),
        })?
        .join("Routes Planner");
    std::fs::create_dir_all(&base).map_err(|e| CommandError {
        kind: "failed",
        message: e.to_string(),
    })?;
    let path = base.join(format!("{}.pdf", safe_file_name(&file_name)));
    std::fs::write(&path, &bytes).map_err(|e| CommandError {
        kind: "failed",
        message: e.to_string(),
    })?;
    let shown = path.to_string_lossy().to_string();
    // Abrir é um favor: se não houver leitor de PDF, o arquivo já está salvo.
    let _ = app.opener().open_path(&shown, None::<&str>);
    use base64::Engine as _;
    Ok(SavedReport {
        path: shown,
        pdf_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
    })
}

#[cfg(test)]
mod report_tests {
    use super::safe_file_name;

    #[test]
    fn nome_de_arquivo_seguro() {
        assert_eq!(safe_file_name("Rota: Lisboa/Porto?"), "Rota- Lisboa-Porto");
        assert_eq!(safe_file_name("../../etc"), "etc");
        assert_eq!(safe_file_name("???"), "relatorio");
        assert_eq!(safe_file_name(&"a".repeat(200)).len(), 80);
    }
}
