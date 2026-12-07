//! Comandos da biblioteca de rotas salvas (gestor de rotas). Só validam a entrada e repassam ao
//! motor (`rotas_core::library`); nada aqui chama serviço externo: tudo vem do banco local.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use rotas_core::library::{
    choose_dir, copy_library, read_pointer, validate_dir, write_pointer, GroupBy, Library, LibraryStats, ListQuery,
    ManagerWindowState, OptimizeResult, RouteGroup, RouteMeta, RouteRecord, RouteSummary, POINTER_FILE,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::commands::CommandError;

/// A biblioteca aberta e o arquivo que guarda a pasta escolhida.
pub struct LibraryState {
    library: Mutex<Option<Arc<Library>>>,
    pointer_file: PathBuf,
    default_dir: PathBuf,
    /// Por que não abriu (pasta sem permissão, banco de versão mais nova…), se não abriu.
    error: Mutex<Option<String>>,
}

impl LibraryState {
    pub fn init(app: &tauri::AppHandle) -> Self {
        let paths = app.path();
        let pointer_file = paths
            .app_config_dir()
            .map(|d| d.join(POINTER_FILE))
            .unwrap_or_else(|_| std::env::temp_dir().join(POINTER_FILE));
        let documents = paths.document_dir().ok();
        let app_data = paths.app_data_dir().ok();
        let default_dir = choose_dir(None, documents.clone(), app_data.clone());
        let dir = choose_dir(read_pointer(&pointer_file), documents, app_data);
        let (library, error) = match validate_dir(&dir).and_then(|d| Library::open(&d)) {
            Ok(lib) => (Some(Arc::new(lib)), None),
            Err(e) => (None, Some(e)),
        };
        Self {
            library: Mutex::new(library),
            pointer_file,
            default_dir,
            error: Mutex::new(error),
        }
    }

    fn current(&self) -> Result<Arc<Library>, CommandError> {
        let guard = self
            .library
            .lock()
            .map_err(|_| failed("Biblioteca indisponível."))?;
        guard.clone().ok_or_else(|| {
            let why = self.error.lock().ok().and_then(|e| e.clone());
            failed(why.unwrap_or_else(|| "A biblioteca de rotas não está aberta.".into()))
        })
    }
}

fn failed(message: impl Into<String>) -> CommandError {
    CommandError {
        kind: "failed",
        message: message.into(),
    }
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError {
        kind: "invalid",
        message: message.into(),
    }
}

/// Onde a biblioteca está e o que tem.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryInfo {
    pub dir: Option<String>,
    pub default_dir: String,
    pub error: Option<String>,
    pub stats: Option<LibraryStats>,
}

#[tauri::command]
pub fn library_info(state: State<'_, LibraryState>) -> LibraryInfo {
    let lib = state.library.lock().ok().and_then(|g| g.clone());
    LibraryInfo {
        dir: lib.as_ref().map(|l| l.dir().to_string_lossy().into_owned()),
        default_dir: state.default_dir.to_string_lossy().into_owned(),
        error: state.error.lock().ok().and_then(|e| e.clone()),
        stats: lib.and_then(|l| l.stats().ok()),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    /// `None` = rota nova; `Some(id)` = substitui a rota que já existe.
    pub id: Option<String>,
    pub meta: RouteMeta,
    /// O retrato completo da rota (locais, tempos, IA, traçado…).
    pub data: Value,
    /// Captura do mapa (JPEG em base64, sem o prefixo `data:`).
    pub map_jpeg_base64: Option<String>,
}

/// Limite da captura que a tela manda (a do mapa tem algumas centenas de KB).
const MAX_MAP_BASE64: usize = 12 * 1024 * 1024;

#[tauri::command]
pub fn library_save(state: State<'_, LibraryState>, input: SaveInput) -> Result<RouteSummary, CommandError> {
    let jpeg = match input.map_jpeg_base64.as_deref().filter(|s| !s.is_empty()) {
        Some(b64) if b64.len() <= MAX_MAP_BASE64 => Some(
            base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|_| invalid("Imagem do mapa inválida."))?,
        ),
        Some(_) => return Err(invalid("Imagem do mapa grande demais.")),
        None => None,
    };
    state
        .current()?
        .save(input.id.as_deref(), &input.meta, &input.data, jpeg.as_deref())
        .map_err(failed)
}

#[tauri::command]
pub fn library_list(
    state: State<'_, LibraryState>,
    query: ListQuery,
) -> Result<Vec<RouteSummary>, CommandError> {
    state.current()?.list(&query).map_err(failed)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListGroupedInput {
    pub query: ListQuery,
    pub group_by: GroupBy,
    pub now_ms: i64,
    pub tz_offset_minutes: i32,
}

#[tauri::command]
pub fn library_list_grouped(
    state: State<'_, LibraryState>,
    input: ListGroupedInput,
) -> Result<Vec<RouteGroup>, CommandError> {
    state
        .current()?
        .list_grouped(&input.query, input.group_by, input.now_ms, input.tz_offset_minutes)
        .map_err(failed)
}

#[tauri::command]
pub fn library_recent(state: State<'_, LibraryState>, count: u32) -> Result<Vec<RouteSummary>, CommandError> {
    state.current()?.recent(count).map_err(failed)
}

#[tauri::command]
pub fn library_get(state: State<'_, LibraryState>, id: String) -> Result<Option<RouteRecord>, CommandError> {
    state.current()?.get(&id).map_err(failed)
}

/// Exclui (`enabled = false`) ou restaura (`true`) uma rota; nada é apagado de verdade.
#[tauri::command]
pub fn library_set_enabled(
    state: State<'_, LibraryState>,
    id: String,
    enabled: bool,
) -> Result<bool, CommandError> {
    state.current()?.set_enabled(&id, enabled).map_err(failed)
}

#[tauri::command]
pub fn library_set_meta(
    state: State<'_, LibraryState>,
    id: String,
    nickname: String,
    favorite: bool,
) -> Result<bool, CommandError> {
    state
        .current()?
        .set_meta(&id, &nickname, favorite)
        .map_err(failed)
}

/// A imagem do mapa da rota, como JPEG em base64 (para o relatório); `None` se não tem.
#[tauri::command]
pub fn library_map(state: State<'_, LibraryState>, id: String) -> Result<Option<String>, CommandError> {
    Ok(state
        .current()?
        .map_jpeg(&id)
        .map_err(failed)?
        .map(|jpeg| base64::engine::general_purpose::STANDARD.encode(jpeg)))
}

/// "Otimizar": apaga de vez as rotas excluídas e os mapas delas.
#[tauri::command]
pub fn library_optimize(state: State<'_, LibraryState>) -> Result<OptimizeResult, CommandError> {
    state.current()?.optimize().map_err(failed)
}

/// Troca a pasta da biblioteca: copia o banco e os mapas para a pasta nova (sem apagar a antiga) e
/// passa a usá-la. A pasta nova não pode ter outra biblioteca.
#[tauri::command]
pub fn library_set_dir(state: State<'_, LibraryState>, path: String) -> Result<LibraryInfo, CommandError> {
    let target = validate_dir(&PathBuf::from(path)).map_err(invalid)?;
    let current_dir = state
        .library
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|l| l.dir().to_path_buf()));
    if let Some(current) = &current_dir {
        copy_library(current, &target).map_err(invalid)?;
    }
    let opened = Library::open(&target).map_err(failed)?;
    write_pointer(&state.pointer_file, &target).map_err(failed)?;
    if let Ok(mut guard) = state.library.lock() {
        *guard = Some(Arc::new(opened));
    }
    if let Ok(mut error) = state.error.lock() {
        *error = None;
    }
    Ok(library_info(state))
}

/// Volta à pasta padrão (Documentos/Routes Planner).
#[tauri::command]
pub fn library_reset_dir(state: State<'_, LibraryState>) -> Result<LibraryInfo, CommandError> {
    let default = state.default_dir.to_string_lossy().into_owned();
    library_set_dir(state, default)
}

/// Abre a pasta da biblioteca no Explorador de Arquivos.
#[tauri::command]
pub fn library_open_dir(app: tauri::AppHandle, state: State<'_, LibraryState>) -> Result<(), CommandError> {
    let dir = state.current()?.dir().to_path_buf();
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| failed(e.to_string()))
}

/// Estado memorizado da janela do gestor de rotas (posição, tamanho, maximizado e fixado).
#[tauri::command]
pub fn library_get_window(state: State<'_, LibraryState>) -> Result<ManagerWindowState, CommandError> {
    state.current()?.manager_window().map_err(failed)
}

/// Guarda no banco local o estado da janela do gestor de rotas (chamado ao fechar o app).
#[tauri::command]
pub fn library_save_window(
    state: State<'_, LibraryState>,
    window: ManagerWindowState,
) -> Result<(), CommandError> {
    state.current()?.save_manager_window(&window).map_err(failed)
}

/// Preferências da tela guardadas no banco local (computador e celular).
#[tauri::command]
pub fn library_get_value(state: State<'_, LibraryState>, key: String) -> Result<Option<String>, CommandError> {
    state.current()?.ui_value(&key).map_err(failed)
}

#[tauri::command]
pub fn library_set_value(
    state: State<'_, LibraryState>,
    key: String,
    value: String,
) -> Result<(), CommandError> {
    state.current()?.set_ui_value(&key, &value).map_err(failed)
}

/// Horários "entre X e Y" para avisar o cliente, um par por chegada.
#[tauri::command]
pub fn arrival_windows(arrivals_ms: Vec<i64>, minutes: u32) -> Vec<(i64, i64)> {
    arrivals_ms
        .into_iter()
        .take(64)
        .map(|at| rotas_core::timefmt::arrival_window(at, minutes))
        .collect()
}

/// Janela do sistema para escolher uma pasta. `None` = a pessoa cancelou (ou não há janela, como no celular).
#[tauri::command]
pub async fn pick_data_folder(app: tauri::AppHandle) -> Result<Option<String>, CommandError> {
    #[cfg(desktop)]
    {
        use tauri_plugin_dialog::DialogExt;
        let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
            .await
            .map_err(|e| failed(e.to_string()))?;
        Ok(picked
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned()))
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(None)
    }
}
