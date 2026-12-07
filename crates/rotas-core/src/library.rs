//! Biblioteca de rotas salvas: banco de dados local (SQLite) e a pasta `saved_maps` com a imagem
//! do mapa de cada rota (JPEG XL). Tudo fica no computador da pessoa, numa pasta que ela escolhe;
//! nada daqui vai para a internet.
//!
//! Cada rota guarda o **retrato completo** do que a tela tinha na hora de salvar (locais com
//! apelidos, permanências, travas, pausas, tempos e horários, traçado pelas ruas, texto da IA,
//! fonte dos dados…) em `data` (JSON), mais colunas resumidas para listar, buscar, filtrar e
//! ordenar sem abrir o retrato. Assim o relatório de uma rota salva se gera depois sem nenhuma
//! consulta a serviço externo e sem recalcular nada.
//!
//! Excluir só marca `enabled = 0` (a rota some das listas, mas pode ser restaurada). "Otimizar"
//! apaga de vez as rotas desativadas e os mapas delas.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, params_from_iter, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::mapimg;

pub const DB_FILE: &str = "rotas.db";
pub const MAPS_DIR: &str = "saved_maps";
const SCHEMA_VERSION: i32 = 2;
/// O retrato de uma rota não passa disto (o traçado pelas ruas é o que mais pesa).
pub const MAX_DATA_BYTES: usize = 6 * 1024 * 1024;
const MAX_TEXT: usize = 300;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// O que se guarda de cada rota além do retrato: as colunas que as listas e os filtros usam.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteMeta {
    /// Apelido dado pela pessoa (pode estar vazio: a lista mostra "Origem → Destino").
    pub nickname: String,
    pub start_label: String,
    pub end_label: String,
    pub round_trip: bool,
    pub stops_count: u32,
    pub total_seconds: f64,
    pub total_meters: f64,
    pub depart_at: Option<i64>,
    pub arrive_at: Option<i64>,
    pub source_label: String,
    pub locked_count: u32,
    pub has_ai: bool,
    pub favorite: bool,
    /// Nomes de todos os locais (início, paradas e fim): entram na busca.
    pub place_labels: Vec<String>,
}

/// Uma rota como aparece nas listas (sem o retrato).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSummary {
    pub id: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub enabled: bool,
    pub has_map: bool,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(flatten)]
    pub meta: RouteMeta,
}

/// Rota inteira: o resumo e o retrato.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteRecord {
    #[serde(flatten)]
    pub summary: RouteSummary,
    pub data: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SortBy {
    #[default]
    Updated,
    Created,
    Name,
    Stops,
    Duration,
    Distance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ListQuery {
    /// Texto da busca: todas as palavras precisam aparecer (apelido ou nome de qualquer local).
    pub text: String,
    pub only_favorites: bool,
    /// `false` = rotas ativas (padrão); `true` = as excluídas (lixeira).
    pub trash: bool,
    pub round_trip: Option<bool>,
    pub min_stops: Option<u32>,
    pub max_stops: Option<u32>,
    pub sort: SortBy,
    pub descending: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

/// Números da biblioteca (para a tela do gestor).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    pub active: u32,
    pub trash: u32,
    pub favorites: u32,
    /// Bytes ocupados pelas imagens dos mapas.
    pub maps_bytes: u64,
    /// Bytes que "Otimizar" libera (mapas das rotas excluídas).
    pub reclaimable_bytes: u64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizeResult {
    pub routes_removed: u32,
    pub maps_removed: u32,
    pub bytes_freed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum GroupBy {
    #[default]
    Date,
    Duration,
    Distance,
    Region,
    Stops,
    RouteType,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ViewMode {
    #[default]
    Thumbnails,
    Icons,
    List,
    Details,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DateBucket {
    Today,
    Yesterday,
    Last7Days,
    ThisMonth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DurationBucket {
    UpTo30m,
    From30mTo1h,
    From1hTo2h,
    From2hTo4h,
    Over4h,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DistanceBucket {
    UpTo10km,
    From10To30km,
    From30To100km,
    From100To300km,
    Over300km,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopsBucket {
    None,
    UpTo3,
    From4To8,
    Over8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GroupKey {
    All,
    DateBucket { bucket: DateBucket },
    DateMonth { year: i32, month: u32 },
    DurationBucket { bucket: DurationBucket },
    DistanceBucket { bucket: DistanceBucket },
    Region { name: Option<String> },
    StopsBucket { bucket: StopsBucket },
    RouteType { round_trip: bool },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteGroup {
    pub id: String,
    pub key: GroupKey,
    pub items: Vec<RouteSummary>,
}

/// Posição, tamanho, fixação e preferências de exibição do gestor de rotas (computador), guardados no banco local.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ManagerWindowState {
    pub pinned: bool,
    pub maximized: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub group_by: GroupBy,
    pub view_mode: ViewMode,
}

/// Texto de busca: tudo em minúsculas e sem acentos.
pub fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect::<String>()
        .to_lowercase()
}

/// `id` seguro para nome de arquivo: só letras, números e hífen.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn clip(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT).collect()
}

pub struct Library {
    dir: PathBuf,
    conn: Mutex<Connection>,
}

fn db_err(e: rusqlite::Error) -> String {
    format!("Banco de rotas: {e}")
}

impl Library {
    /// Abre (ou cria) a biblioteca na pasta `dir`.
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir.join(MAPS_DIR))
            .map_err(|e| format!("Não foi possível criar a pasta: {e}"))?;
        let conn = Connection::open(dir.join(DB_FILE)).map_err(db_err)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
            .map_err(db_err)?;
        let library = Self {
            dir: dir.to_path_buf(),
            conn: Mutex::new(conn),
        };
        library.migrate()?;
        Ok(library)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "Banco de rotas indisponível.".to_owned())
    }

    fn migrate(&self) -> Result<(), String> {
        let conn = self.lock()?;
        let version: i32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db_err)?;
        if version > SCHEMA_VERSION {
            return Err("O banco de rotas é de uma versão mais nova do app.".into());
        }
        if version < 1 {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS routes (
                    id TEXT PRIMARY KEY,
                    nickname TEXT NOT NULL DEFAULT '',
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    favorite INTEGER NOT NULL DEFAULT 0,
                    start_label TEXT NOT NULL DEFAULT '',
                    end_label TEXT NOT NULL DEFAULT '',
                    round_trip INTEGER NOT NULL DEFAULT 0,
                    stops_count INTEGER NOT NULL DEFAULT 0,
                    total_seconds REAL NOT NULL DEFAULT 0,
                    total_meters REAL NOT NULL DEFAULT 0,
                    depart_at INTEGER,
                    arrive_at INTEGER,
                    source_label TEXT NOT NULL DEFAULT '',
                    locked_count INTEGER NOT NULL DEFAULT 0,
                    has_ai INTEGER NOT NULL DEFAULT 0,
                    map_file TEXT,
                    place_labels TEXT NOT NULL DEFAULT '[]',
                    search_text TEXT NOT NULL DEFAULT '',
                    data TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_routes_enabled_updated ON routes (enabled, updated_at DESC);",
            )
            .map_err(db_err)?;
        }
        if version < 2 {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS ui_settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );",
            )
            .map_err(db_err)?;
        }
        conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))
            .map_err(db_err)?;
        Ok(())
    }

    fn map_path(&self, id: &str) -> PathBuf {
        self.dir.join(MAPS_DIR).join(format!("{id}.jxl"))
    }

    /// Salva uma rota nova (`id = None`) ou substitui a existente (`Some(id)`), com o retrato e,
    /// se houver, a captura do mapa (JPEG). Devolve o resumo salvo.
    pub fn save(
        &self,
        id: Option<&str>,
        meta: &RouteMeta,
        data: &Value,
        map_jpeg: Option<&[u8]>,
    ) -> Result<RouteSummary, String> {
        let text = serde_json::to_string(data).map_err(|e| e.to_string())?;
        if text.len() > MAX_DATA_BYTES {
            return Err("A rota é grande demais para salvar.".into());
        }
        let id = match id {
            Some(id) if valid_id(id) => id.to_owned(),
            Some(_) => return Err("Identificador de rota inválido.".into()),
            None => new_id(),
        };
        let place_labels: Vec<String> = meta.place_labels.iter().take(60).map(|l| clip(l)).collect();
        let search = fold(&format!("{} {}", meta.nickname, place_labels.join(" ")));
        let now = now_ms();
        let (created_at, had_map) = {
            let conn = self.lock()?;
            let existing: Option<(i64, Option<String>)> = conn
                .query_row(
                    "SELECT created_at, map_file FROM routes WHERE id = ?1",
                    [&id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db_err)?;
            let created_at = existing.as_ref().map_or(now, |e| e.0);
            let had_map = existing.is_some_and(|e| e.1.is_some());
            conn.execute(
                "INSERT INTO routes (id, nickname, created_at, updated_at, enabled, favorite, start_label, end_label,
                    round_trip, stops_count, total_seconds, total_meters, depart_at, arrive_at, source_label,
                    locked_count, has_ai, place_labels, search_text, data)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
                 ON CONFLICT(id) DO UPDATE SET nickname = ?2, updated_at = ?4, enabled = 1, favorite = ?5,
                    start_label = ?6, end_label = ?7, round_trip = ?8, stops_count = ?9, total_seconds = ?10,
                    total_meters = ?11, depart_at = ?12, arrive_at = ?13, source_label = ?14, locked_count = ?15,
                    has_ai = ?16, place_labels = ?17, search_text = ?18, data = ?19",
                params![
                    id,
                    clip(&meta.nickname),
                    created_at,
                    now,
                    meta.favorite,
                    clip(&meta.start_label),
                    clip(&meta.end_label),
                    meta.round_trip,
                    meta.stops_count,
                    meta.total_seconds,
                    meta.total_meters,
                    meta.depart_at,
                    meta.arrive_at,
                    clip(&meta.source_label),
                    meta.locked_count,
                    meta.has_ai,
                    serde_json::to_string(&place_labels).map_err(|e| e.to_string())?,
                    search,
                    text,
                ],
            )
            .map_err(db_err)?;
            (created_at, had_map)
        };
        // A imagem do mapa: nova captura substitui a anterior; sem captura, fica a que já havia.
        if let Some(jpeg) = map_jpeg {
            let jxl = mapimg::jpeg_to_jxl(jpeg, mapimg::MAX_WIDTH)?;
            std::fs::write(self.map_path(&id), jxl)
                .map_err(|e| format!("Não foi possível guardar o mapa: {e}"))?;
            self.lock()?
                .execute(
                    "UPDATE routes SET map_file = ?2 WHERE id = ?1",
                    params![id, format!("{id}.jxl")],
                )
                .map_err(db_err)?;
        }
        let out_meta = RouteMeta {
            nickname: clip(&meta.nickname),
            start_label: clip(&meta.start_label),
            end_label: clip(&meta.end_label),
            place_labels,
            source_label: clip(&meta.source_label),
            ..meta.clone()
        };
        Ok(RouteSummary {
            id: id.clone(),
            created_at,
            updated_at: now,
            enabled: true,
            has_map: map_jpeg.is_some() || had_map,
            region: extract_region(&out_meta),
            meta: out_meta,
        })
    }

    fn row_summary(r: &rusqlite::Row<'_>) -> rusqlite::Result<RouteSummary> {
        let labels: String = r.get("place_labels")?;
        let meta = RouteMeta {
            nickname: r.get("nickname")?,
            start_label: r.get("start_label")?,
            end_label: r.get("end_label")?,
            round_trip: r.get("round_trip")?,
            stops_count: r.get("stops_count")?,
            total_seconds: r.get("total_seconds")?,
            total_meters: r.get("total_meters")?,
            depart_at: r.get("depart_at")?,
            arrive_at: r.get("arrive_at")?,
            source_label: r.get("source_label")?,
            locked_count: r.get("locked_count")?,
            has_ai: r.get("has_ai")?,
            favorite: r.get("favorite")?,
            place_labels: serde_json::from_str(&labels).unwrap_or_default(),
        };
        Ok(RouteSummary {
            id: r.get("id")?,
            created_at: r.get("created_at")?,
            updated_at: r.get("updated_at")?,
            enabled: r.get("enabled")?,
            has_map: r.get::<_, Option<String>>("map_file")?.is_some(),
            region: extract_region(&meta),
            meta,
        })
    }

    const SUMMARY_COLUMNS: &'static str = "id, nickname, created_at, updated_at, enabled, favorite, start_label, end_label, \
        round_trip, stops_count, total_seconds, total_meters, depart_at, arrive_at, source_label, locked_count, has_ai, \
        map_file, place_labels";

    /// Lista com busca, filtros e ordem. Só lê as colunas resumidas.
    pub fn list(&self, query: &ListQuery) -> Result<Vec<RouteSummary>, String> {
        let mut sql = format!("SELECT {} FROM routes WHERE enabled = ?", Self::SUMMARY_COLUMNS);
        let mut args: Vec<rusqlite::types::Value> = vec![i64::from(!query.trash).into()];
        for word in fold(&query.text).split_whitespace().take(8) {
            sql.push_str(" AND search_text LIKE ? ESCAPE '\\'");
            let escaped = word.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            args.push(format!("%{escaped}%").into());
        }
        if query.only_favorites {
            sql.push_str(" AND favorite = 1");
        }
        if let Some(round) = query.round_trip {
            sql.push_str(" AND round_trip = ?");
            args.push(i64::from(round).into());
        }
        if let Some(min) = query.min_stops {
            sql.push_str(" AND stops_count >= ?");
            args.push(i64::from(min).into());
        }
        if let Some(max) = query.max_stops {
            sql.push_str(" AND stops_count <= ?");
            args.push(i64::from(max).into());
        }
        let column = match query.sort {
            SortBy::Updated => "updated_at",
            SortBy::Created => "created_at",
            SortBy::Name => "(CASE WHEN nickname <> '' THEN lower(nickname) ELSE lower(start_label) END)",
            SortBy::Stops => "stops_count",
            SortBy::Duration => "total_seconds",
            SortBy::Distance => "total_meters",
        };
        sql.push_str(&format!(
            " ORDER BY {column} {}, updated_at DESC LIMIT ? OFFSET ?",
            if query.descending { "DESC" } else { "ASC" }
        ));
        args.push(i64::from(query.limit.unwrap_or(500).min(1000)).into());
        args.push(i64::from(query.offset.unwrap_or(0)).into());
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(params_from_iter(args), Self::row_summary)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    }

    /// Lista com busca, filtros, ordem e agrupamento (datas, tempo, distância, região, paradas, tipo ou sem).
    pub fn list_grouped(
        &self,
        query: &ListQuery,
        group_by: GroupBy,
        now_ms: i64,
        tz_offset_minutes: i32,
    ) -> Result<Vec<RouteGroup>, String> {
        let rows = self.list(query)?;
        Ok(group_routes(
            rows,
            group_by,
            query.sort,
            query.descending,
            now_ms,
            tz_offset_minutes,
        ))
    }

    /// As últimas `n` rotas ativas salvas (mais recentes primeiro).
    pub fn recent(&self, n: u32) -> Result<Vec<RouteSummary>, String> {
        self.list(&ListQuery {
            sort: SortBy::Updated,
            descending: true,
            limit: Some(n.min(50)),
            ..ListQuery::default()
        })
    }

    pub fn get(&self, id: &str) -> Result<Option<RouteRecord>, String> {
        if !valid_id(id) {
            return Ok(None);
        }
        let conn = self.lock()?;
        let sql = format!("SELECT {}, data FROM routes WHERE id = ?1", Self::SUMMARY_COLUMNS);
        conn.query_row(&sql, [id], |r| {
            let summary = Self::row_summary(r)?;
            let data: String = r.get("data")?;
            Ok(RouteRecord {
                summary,
                data: serde_json::from_str(&data).unwrap_or(Value::Null),
            })
        })
        .optional()
        .map_err(db_err)
    }

    /// Exclui (`false`) ou restaura (`true`): só muda o `enabled`; nada é apagado.
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<bool, String> {
        if !valid_id(id) {
            return Ok(false);
        }
        let changed = self
            .lock()?
            .execute(
                "UPDATE routes SET enabled = ?2 WHERE id = ?1",
                params![id, enabled],
            )
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    /// Apelido e favorita, sem mexer no retrato.
    pub fn set_meta(&self, id: &str, nickname: &str, favorite: bool) -> Result<bool, String> {
        if !valid_id(id) {
            return Ok(false);
        }
        let conn = self.lock()?;
        let labels: Option<String> = conn
            .query_row("SELECT place_labels FROM routes WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db_err)?;
        let Some(labels) = labels else { return Ok(false) };
        let labels: Vec<String> = serde_json::from_str(&labels).unwrap_or_default();
        let search = fold(&format!("{} {}", nickname, labels.join(" ")));
        let changed = conn
            .execute(
                "UPDATE routes SET nickname = ?2, favorite = ?3, search_text = ?4 WHERE id = ?1",
                params![id, clip(nickname), favorite, search],
            )
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    /// A imagem do mapa de uma rota, já como JPEG para o relatório. `None` se a rota não tem mapa.
    pub fn map_jpeg(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
        if !valid_id(id) {
            return Ok(None);
        }
        let path = self.map_path(id);
        if !path.is_file() {
            return Ok(None);
        }
        let jxl = std::fs::read(path).map_err(|e| e.to_string())?;
        mapimg::jxl_to_jpeg(&jxl, mapimg::REPORT_JPEG_QUALITY).map(Some)
    }

    fn maps_size(&self, only_ids: Option<&[String]>) -> u64 {
        let Ok(entries) = std::fs::read_dir(self.dir.join(MAPS_DIR)) else {
            return 0;
        };
        entries
            .flatten()
            .filter(|e| {
                only_ids.is_none_or(|ids| {
                    e.path()
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|stem| ids.iter().any(|i| i == stem))
                })
            })
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    pub fn stats(&self) -> Result<LibraryStats, String> {
        let (active, trash, favorites) = {
            let conn = self.lock()?;
            let count =
                |sql: &str| -> Result<u32, String> { conn.query_row(sql, [], |r| r.get(0)).map_err(db_err) };
            (
                count("SELECT COUNT(*) FROM routes WHERE enabled = 1")?,
                count("SELECT COUNT(*) FROM routes WHERE enabled = 0")?,
                count("SELECT COUNT(*) FROM routes WHERE enabled = 1 AND favorite = 1")?,
            )
        };
        let trash_ids = self.disabled_ids()?;
        Ok(LibraryStats {
            active,
            trash,
            favorites,
            maps_bytes: self.maps_size(None),
            reclaimable_bytes: self.maps_size(Some(&trash_ids)),
            path: self.dir.to_string_lossy().into_owned(),
        })
    }

    fn disabled_ids(&self) -> Result<Vec<String>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT id FROM routes WHERE enabled = 0")
            .map_err(db_err)?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(ids)
    }

    /// "Otimizar": apaga de vez as rotas com `enabled = 0` e os mapas delas (e mapas soltos que não
    /// pertencem a nenhuma rota), e compacta o banco.
    pub fn optimize(&self) -> Result<OptimizeResult, String> {
        let ids = self.disabled_ids()?;
        let mut maps_removed = 0;
        let mut bytes_freed = 0u64;
        let mut remove_map = |path: &Path| {
            if let Ok(meta) = std::fs::metadata(path) {
                if std::fs::remove_file(path).is_ok() {
                    maps_removed += 1;
                    bytes_freed += meta.len();
                }
            }
        };
        for id in &ids {
            remove_map(&self.map_path(id));
        }
        {
            let conn = self.lock()?;
            conn.execute("DELETE FROM routes WHERE enabled = 0", [])
                .map_err(db_err)?;
        }
        // Mapas órfãos: arquivos que nenhuma rota usa mais.
        let keep: Vec<String> = {
            let conn = self.lock()?;
            let mut stmt = conn.prepare("SELECT id FROM routes").map_err(db_err)?;
            let ids = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_err)?;
            ids
        };
        if let Ok(entries) = std::fs::read_dir(self.dir.join(MAPS_DIR)) {
            for entry in entries.flatten() {
                let path = entry.path();
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if path.extension().and_then(|e| e.to_str()) == Some("jxl") && !keep.iter().any(|k| k == stem)
                {
                    remove_map(&path);
                }
            }
        }
        self.lock()?.execute_batch("VACUUM;").map_err(db_err)?;
        Ok(OptimizeResult {
            routes_removed: ids.len() as u32,
            maps_removed,
            bytes_freed,
        })
    }

    /// Chaves de preferências que a tela pode guardar no banco.
    const UI_KEYS: [&'static str; 1] = ["app_settings"];
    /// Tamanho máximo de um valor guardado (texto JSON).
    const MAX_UI_VALUE_BYTES: usize = 256 * 1024;

    /// Lê um valor guardado pela tela (`None` se nunca foi gravado).
    pub fn ui_value(&self, key: &str) -> Result<Option<String>, String> {
        if !Self::UI_KEYS.contains(&key) {
            return Err("Chave desconhecida.".into());
        }
        self.lock()?
            .query_row("SELECT value FROM ui_settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(db_err)
    }

    /// Grava um valor da tela; tem de ser JSON válido.
    pub fn set_ui_value(&self, key: &str, value: &str) -> Result<(), String> {
        if !Self::UI_KEYS.contains(&key) {
            return Err("Chave desconhecida.".into());
        }
        if value.len() > Self::MAX_UI_VALUE_BYTES || serde_json::from_str::<Value>(value).is_err() {
            return Err("Valor inválido.".into());
        }
        self.lock()?
            .execute(
                "INSERT INTO ui_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = ?2",
                params![key, value],
            )
            .map_err(db_err)?;
        Ok(())
    }

    const MANAGER_WINDOW_KEY: &'static str = "manager_window";

    /// Lê a posição, o tamanho e o estado da janela do gestor de rotas guardados no banco local.
    pub fn manager_window(&self) -> Result<ManagerWindowState, String> {
        let conn = self.lock()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM ui_settings WHERE key = ?1",
                [Self::MANAGER_WINDOW_KEY],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        Ok(raw
            .and_then(|s| serde_json::from_str::<ManagerWindowState>(&s).ok())
            .unwrap_or_default())
    }

    /// Guarda no banco local a posição, o tamanho, o maximizado e o pino da janela do gestor de rotas.
    pub fn save_manager_window(&self, state: &ManagerWindowState) -> Result<(), String> {
        let clean_coord = |v: Option<f64>| v.filter(|n| n.is_finite()).map(|n| n.clamp(-5_000.0, 20_000.0));
        let clean_size = |v: Option<f64>| v.filter(|n| n.is_finite()).map(|n| n.clamp(320.0, 20_000.0));
        let sanitized = ManagerWindowState {
            pinned: state.pinned,
            maximized: state.maximized,
            x: clean_coord(state.x),
            y: clean_coord(state.y),
            width: clean_size(state.width),
            height: clean_size(state.height),
            group_by: state.group_by,
            view_mode: state.view_mode,
        };
        let text = serde_json::to_string(&sanitized).map_err(|e| e.to_string())?;
        self.lock()?
            .execute(
                "INSERT INTO ui_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = ?2",
                params![Self::MANAGER_WINDOW_KEY, text],
            )
            .map_err(db_err)?;
        Ok(())
    }
}

/// Identificador novo: hora em milissegundos e um contador (sem depender de gerador aleatório).
fn new_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("r{:x}-{:x}-{:04x}", now_ms(), std::process::id(), n & 0xffff)
}

// ---------- Região e agrupamento de rotas ----------

fn is_numeric_or_postal(part: &str) -> bool {
    let s = part.trim();
    if s.is_empty() {
        return true;
    }
    // Número de porta ("120", "45B", "s/n") ou código postal ("01310-100", "1000-001", "28013").
    if s.eq_ignore_ascii_case("s/n") {
        return true;
    }
    let digits = s.chars().filter(char::is_ascii_digit).count();
    let letters = s.chars().filter(|c| c.is_alphabetic()).count();
    (digits > 0 && letters <= 1 && s.chars().all(|c| c.is_alphanumeric() || c == '-' || c == ' '))
        || (digits >= 4 && s.len() <= 10 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ' '))
}

fn is_country(folded: &str) -> bool {
    matches!(
        folded,
        "brasil"
            | "brazil"
            | "portugal"
            | "espanha"
            | "espana"
            | "spain"
            | "reino unido"
            | "united kingdom"
            | "uk"
            | "england"
            | "scotland"
            | "wales"
            | "northern ireland"
            | "franca"
            | "france"
            | "italia"
            | "italy"
            | "alemanha"
            | "deutschland"
            | "germany"
            | "argentina"
            | "uruguai"
            | "uruguay"
            | "paraguai"
            | "paraguay"
            | "chile"
            | "estados unidos"
            | "united states"
            | "usa"
    )
}

fn is_uf_code(part: &str) -> bool {
    let s = part.trim();
    s.len() == 2 && s.chars().all(|c| c.is_ascii_uppercase())
}

fn clean_segment(raw: &str) -> String {
    let mut s = raw.trim();
    // "120 - Centro" → "Centro"
    if let Some((left, right)) = s.split_once(" - ") {
        if is_numeric_or_postal(left) && !right.trim().is_empty() {
            s = right.trim();
        }
    }
    // "Curitiba - PR" ou "Curitiba/PR" → "Curitiba"
    for sep in [" - ", " – ", "/"] {
        if let Some((left, right)) = s.rsplit_once(sep) {
            if is_uf_code(right) && !left.trim().is_empty() {
                s = left.trim();
                break;
            }
        }
    }
    s.to_owned()
}

fn looks_like_street(part: &str) -> bool {
    let f = fold(part);
    let first = f.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "rua"
            | "r."
            | "avenida"
            | "av."
            | "av"
            | "travessa"
            | "tv."
            | "estrada"
            | "est."
            | "rodovia"
            | "rod."
            | "alameda"
            | "al."
            | "calcada"
            | "largo"
            | "praca"
            | "street"
            | "st"
            | "st."
            | "road"
            | "rd"
            | "rd."
            | "avenue"
            | "ave"
            | "calle"
            | "paseo"
            | "autovia"
    )
}

fn region_from_label(label: &str, require_multi: bool) -> Option<String> {
    let trimmed = label.trim();
    if trimmed.is_empty() || crate::coords::parse_coordinates(trimmed).is_some() {
        return None;
    }
    let raw_parts: Vec<&str> = trimmed.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    if require_multi && raw_parts.len() < 2 {
        return None;
    }
    let mut parts: Vec<String> = raw_parts
        .into_iter()
        .map(clean_segment)
        .filter(|p| !p.is_empty() && !is_numeric_or_postal(p) && crate::coords::parse_coordinates(p).is_none())
        .collect();
    while parts.len() >= 2 && is_country(&fold(parts.last().unwrap())) {
        parts.pop();
    }
    while parts.len() >= 2 && is_uf_code(parts.last().unwrap()) {
        parts.pop();
    }
    if parts.is_empty() {
        return None;
    }
    if parts.len() >= 2 {
        // De trás para frente, prefere o trecho que representa cidade/bairro (não logradouro).
        if let Some(found) = parts[1..].iter().rev().find(|p| !looks_like_street(p)) {
            return Some(found.clone());
        }
        return None;
    }
    let only = &parts[0];
    (!looks_like_street(only) && !is_country(&fold(only))).then(|| only.clone())
}

/// Extrai a região (cidade ou bairro/zona) representativa da rota a partir dos rótulos salvos.
pub fn extract_region(meta: &RouteMeta) -> Option<String> {
    let candidates = std::iter::once(meta.start_label.as_str())
        .chain(std::iter::once(meta.end_label.as_str()))
        .chain(meta.place_labels.iter().map(String::as_str));
    for label in candidates.clone() {
        if let Some(reg) = region_from_label(label, true) {
            return Some(reg);
        }
    }
    for label in candidates {
        if let Some(reg) = region_from_label(label, false) {
            return Some(reg);
        }
    }
    None
}

/// Converte dias desde 1970-01-01 em `(ano, mês 1..=12, dia 1..=31)` (algoritmo civil de Hinnant).
fn civil_from_days(days_since_epoch: i64) -> (i32, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m, d)
}

/// Agrupa uma lista já filtrada e ordenada de rotas conforme `group_by`.
pub fn group_routes(
    rows: Vec<RouteSummary>,
    group_by: GroupBy,
    sort: SortBy,
    descending: bool,
    now_ms: i64,
    tz_offset_minutes: i32,
) -> Vec<RouteGroup> {
    if rows.is_empty() {
        return Vec::new();
    }
    if group_by == GroupBy::None {
        return vec![RouteGroup {
            id: "all".into(),
            key: GroupKey::All,
            items: rows,
        }];
    }

    let tz_ms = i64::from(tz_offset_minutes.clamp(-840, 840)) * 60_000;
    let today_days = (now_ms + tz_ms).div_euclid(86_400_000);
    let (now_y, now_m, _) = civil_from_days(today_days);

    struct Bucket {
        rank: i64,
        alpha: String,
        id: String,
        key: GroupKey,
        items: Vec<RouteSummary>,
    }

    let mut buckets: Vec<Bucket> = Vec::new();
    for row in rows {
        let (rank, alpha, id, key) = match group_by {
            GroupBy::None => unreachable!(),
            GroupBy::Date => {
                let ts = if sort == SortBy::Created {
                    row.created_at
                } else {
                    row.updated_at
                };
                let row_days = (ts + tz_ms).div_euclid(86_400_000);
                let (ry, rm, _) = civil_from_days(row_days);
                let diff = today_days - row_days;
                if diff <= 0 {
                    (
                        0,
                        String::new(),
                        "date:today".into(),
                        GroupKey::DateBucket {
                            bucket: DateBucket::Today,
                        },
                    )
                } else if diff == 1 {
                    (
                        1,
                        String::new(),
                        "date:yesterday".into(),
                        GroupKey::DateBucket {
                            bucket: DateBucket::Yesterday,
                        },
                    )
                } else if (2..=6).contains(&diff) {
                    (
                        2,
                        String::new(),
                        "date:last7".into(),
                        GroupKey::DateBucket {
                            bucket: DateBucket::Last7Days,
                        },
                    )
                } else if ry == now_y && rm == now_m {
                    (
                        3,
                        String::new(),
                        "date:month".into(),
                        GroupKey::DateBucket {
                            bucket: DateBucket::ThisMonth,
                        },
                    )
                } else {
                    let months_ago = i64::from(now_y - ry) * 12 + i64::from(now_m as i32 - rm as i32);
                    (
                        10_000 + months_ago,
                        String::new(),
                        format!("date:{ry:04}-{rm:02}"),
                        GroupKey::DateMonth { year: ry, month: rm },
                    )
                }
            }
            GroupBy::Duration => {
                let s = row.meta.total_seconds;
                let (r, b) = if s <= 1_800.0 {
                    (0, DurationBucket::UpTo30m)
                } else if s <= 3_600.0 {
                    (1, DurationBucket::From30mTo1h)
                } else if s <= 7_200.0 {
                    (2, DurationBucket::From1hTo2h)
                } else if s <= 14_400.0 {
                    (3, DurationBucket::From2hTo4h)
                } else {
                    (4, DurationBucket::Over4h)
                };
                (
                    r,
                    String::new(),
                    format!("dur:{r}"),
                    GroupKey::DurationBucket { bucket: b },
                )
            }
            GroupBy::Distance => {
                let m = row.meta.total_meters;
                let (r, b) = if m <= 10_000.0 {
                    (0, DistanceBucket::UpTo10km)
                } else if m <= 30_000.0 {
                    (1, DistanceBucket::From10To30km)
                } else if m <= 100_000.0 {
                    (2, DistanceBucket::From30To100km)
                } else if m <= 300_000.0 {
                    (3, DistanceBucket::From100To300km)
                } else {
                    (4, DistanceBucket::Over300km)
                };
                (
                    r,
                    String::new(),
                    format!("dist:{r}"),
                    GroupKey::DistanceBucket { bucket: b },
                )
            }
            GroupBy::Region => match row.region.clone() {
                Some(name) => {
                    let f = fold(&name);
                    (
                        0,
                        f.clone(),
                        format!("reg:{f}"),
                        GroupKey::Region { name: Some(name) },
                    )
                }
                None => (
                    1,
                    String::new(),
                    "reg:_none".into(),
                    GroupKey::Region { name: None },
                ),
            },
            GroupBy::Stops => {
                let n = row.meta.stops_count;
                let (r, b) = if n == 0 {
                    (0, StopsBucket::None)
                } else if n <= 3 {
                    (1, StopsBucket::UpTo3)
                } else if n <= 8 {
                    (2, StopsBucket::From4To8)
                } else {
                    (3, StopsBucket::Over8)
                };
                (
                    r,
                    String::new(),
                    format!("stops:{r}"),
                    GroupKey::StopsBucket { bucket: b },
                )
            }
            GroupBy::RouteType => {
                let rt = row.meta.round_trip;
                (
                    if rt { 0 } else { 1 },
                    String::new(),
                    if rt { "type:round".into() } else { "type:oneway".into() },
                    GroupKey::RouteType { round_trip: rt },
                )
            }
        };

        if let Some(existing) = buckets.iter_mut().find(|b| b.id == id) {
            existing.items.push(row);
        } else {
            buckets.push(Bucket {
                rank,
                alpha,
                id,
                key,
                items: vec![row],
            });
        }
    }

    let reverse_rank = match group_by {
        GroupBy::Date => !descending,
        GroupBy::Duration => sort == SortBy::Duration && descending,
        GroupBy::Distance => sort == SortBy::Distance && descending,
        GroupBy::Stops => sort == SortBy::Stops && descending,
        GroupBy::Region | GroupBy::RouteType | GroupBy::None => false,
    };
    let reverse_alpha = group_by == GroupBy::Region && sort == SortBy::Name && descending;

    buckets.sort_by(|a, b| {
        let rank_cmp = if reverse_rank {
            b.rank.cmp(&a.rank)
        } else {
            a.rank.cmp(&b.rank)
        };
        rank_cmp.then_with(|| {
            if reverse_alpha {
                b.alpha.cmp(&a.alpha)
            } else {
                a.alpha.cmp(&b.alpha)
            }
        })
    });

    buckets
        .into_iter()
        .map(|b| RouteGroup {
            id: b.id,
            key: b.key,
            items: b.items,
        })
        .collect()
}

// ---------- Onde a biblioteca fica ----------

/// Nome do arquivo (na pasta de configuração do app) que guarda a pasta escolhida.
pub const POINTER_FILE: &str = "local.json";
/// Nome da pasta padrão, dentro de Documentos (uma pasta do próprio usuário: não pede administrador).
pub const DEFAULT_FOLDER: &str = "Routes Planner";

/// A pasta guardada no arquivo de configuração, se houver e for um caminho absoluto.
pub fn read_pointer(file: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(file).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let dir = PathBuf::from(value.get("dataDir")?.as_str()?);
    dir.is_absolute().then_some(dir)
}

pub fn write_pointer(file: &Path, dir: &Path) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::json!({ "dataDir": dir.to_string_lossy() });
    std::fs::write(
        file,
        serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

/// A pasta que vale: a escolhida pela pessoa; senão `Documentos/Routes Planner`; senão uma pasta
/// dentro dos dados do app. Todas são do próprio usuário (nenhuma pede permissão de administrador).
pub fn choose_dir(
    pointer: Option<PathBuf>,
    documents: Option<PathBuf>,
    app_data: Option<PathBuf>,
) -> PathBuf {
    pointer
        .or_else(|| documents.map(|d| d.join(DEFAULT_FOLDER)))
        .or_else(|| app_data.map(|d| d.join("biblioteca")))
        .unwrap_or_else(|| std::env::temp_dir().join(DEFAULT_FOLDER))
}

/// Confere se dá para guardar a biblioteca na pasta (caminho absoluto, que se pode criar e escrever)
/// e devolve o caminho. Recusa a raiz de um disco.
pub fn validate_dir(dir: &Path) -> Result<PathBuf, String> {
    if !dir.is_absolute() {
        return Err("Escolha uma pasta completa (caminho absoluto).".into());
    }
    if dir.parent().is_none() {
        return Err("Escolha uma pasta dentro do disco, não a raiz dele.".into());
    }
    std::fs::create_dir_all(dir).map_err(|_| "Não foi possível criar a pasta. Escolha outra.".to_owned())?;
    let probe = dir.join(".teste-escrita");
    std::fs::write(&probe, b"ok")
        .map_err(|_| "Sem permissão para gravar nesta pasta. Escolha outra.".to_owned())?;
    let _ = std::fs::remove_file(probe);
    Ok(dir.to_path_buf())
}

/// Copia a biblioteca (banco e `saved_maps`) de uma pasta para outra, para trocar o local de
/// armazenamento. Não apaga a origem. A pasta de destino não pode ter outra biblioteca.
pub fn copy_library(from: &Path, to: &Path) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    if to.join(DB_FILE).exists() {
        return Err("A pasta escolhida já tem um banco de rotas.".into());
    }
    std::fs::create_dir_all(to.join(MAPS_DIR)).map_err(|e| format!("Não foi possível criar a pasta: {e}"))?;
    if from.join(DB_FILE).is_file() {
        // Junta o log (WAL) ao banco antes de copiar.
        if let Ok(conn) = Connection::open(from.join(DB_FILE)) {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        std::fs::copy(from.join(DB_FILE), to.join(DB_FILE)).map_err(|e| e.to_string())?;
    }
    if let Ok(entries) = std::fs::read_dir(from.join(MAPS_DIR)) {
        for entry in entries.flatten() {
            if entry.path().is_file() {
                std::fs::copy(entry.path(), to.join(MAPS_DIR).join(entry.file_name()))
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rotas-lib-{name}-{}-{}", std::process::id(), now_ms()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn meta(nick: &str, start: &str, end: &str, stops: u32, seconds: f64) -> RouteMeta {
        RouteMeta {
            nickname: nick.into(),
            start_label: start.into(),
            end_label: end.into(),
            round_trip: end.is_empty(),
            stops_count: stops,
            total_seconds: seconds,
            total_meters: seconds * 10.0,
            depart_at: Some(1_700_000_000_000),
            arrive_at: Some(1_700_000_000_000 + (seconds * 1000.0) as i64),
            source_label: "Google com trânsito".into(),
            locked_count: 1,
            has_ai: true,
            favorite: false,
            place_labels: vec![start.into(), "Padaria São João".into(), end.into()],
        }
    }

    #[test]
    fn salva_le_e_atualiza_mantendo_a_data_de_criacao() {
        let dir = temp_dir("salva");
        let lib = Library::open(&dir).unwrap();
        let data = json!({ "route": { "stops": [{ "label": "A" }] }, "ai": "Boa ordem." });
        let saved = lib
            .save(None, &meta("Entregas", "Praça", "Belém", 2, 1800.0), &data, None)
            .unwrap();
        assert!(saved.enabled && !saved.has_map);
        let got = lib.get(&saved.id).unwrap().unwrap();
        assert_eq!(got.data, data);
        assert_eq!(got.summary.meta.nickname, "Entregas");
        // Atualizar a mesma rota: mesmo id, mesma criação, retrato novo.
        let again = lib
            .save(
                Some(&saved.id),
                &meta("Entregas 2", "Praça", "Belém", 3, 2400.0),
                &json!({ "v": 2 }),
                None,
            )
            .unwrap();
        assert_eq!(again.id, saved.id);
        assert_eq!(again.created_at, saved.created_at);
        assert!(again.updated_at >= saved.updated_at);
        assert_eq!(lib.get(&saved.id).unwrap().unwrap().data, json!({ "v": 2 }));
        assert_eq!(lib.list(&ListQuery::default()).unwrap().len(), 1);
        // Id estranho (caminho) é recusado.
        assert!(lib
            .save(Some("../x"), &meta("x", "a", "b", 1, 1.0), &json!({}), None)
            .is_err());
        assert!(lib.get("../x").unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn busca_sem_acento_filtra_e_ordena() {
        let dir = temp_dir("busca");
        let lib = Library::open(&dir).unwrap();
        let a = lib
            .save(
                None,
                &meta("Manhã", "Lisboa", "Belém", 2, 3000.0),
                &json!({}),
                None,
            )
            .unwrap();
        let b = lib
            .save(None, &meta("", "Porto", "", 5, 9000.0), &json!({}), None)
            .unwrap();
        let c = lib
            .save(
                None,
                &meta("Tarde", "Faro", "Tavira", 8, 6000.0),
                &json!({}),
                None,
            )
            .unwrap();
        lib.set_meta(&c.id, "Tarde", true).unwrap();
        let q = |text: &str| ListQuery {
            text: text.into(),
            ..ListQuery::default()
        };
        // Sem acento e sem diferença de caixa, em qualquer local da rota.
        assert_eq!(lib.list(&q("belem")).unwrap().len(), 1);
        assert_eq!(lib.list(&q("MANHA")).unwrap()[0].id, a.id);
        assert_eq!(lib.list(&q("sao joao")).unwrap().len(), 3); // todas têm a Padaria São João
        assert_eq!(lib.list(&q("faro tavira")).unwrap()[0].id, c.id); // todas as palavras
        assert!(lib.list(&q("nada disso")).unwrap().is_empty());
        // Caracteres especiais do LIKE não viram curinga.
        assert!(lib.list(&q("%")).unwrap().is_empty());
        assert!(lib.list(&q("_")).unwrap().is_empty());
        // Filtros.
        assert_eq!(
            lib.list(&ListQuery {
                only_favorites: true,
                ..ListQuery::default()
            })
            .unwrap()[0]
                .id,
            c.id
        );
        assert_eq!(
            lib.list(&ListQuery {
                round_trip: Some(true),
                ..ListQuery::default()
            })
            .unwrap()[0]
                .id,
            b.id
        );
        assert_eq!(
            lib.list(&ListQuery {
                min_stops: Some(3),
                max_stops: Some(6),
                ..ListQuery::default()
            })
            .unwrap()[0]
                .id,
            b.id
        );
        // Ordem: mais longas primeiro; por nome (apelido, senão a origem).
        let by_time = lib
            .list(&ListQuery {
                sort: SortBy::Duration,
                descending: true,
                ..ListQuery::default()
            })
            .unwrap();
        assert_eq!(
            by_time.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            [b.id.clone(), c.id.clone(), a.id.clone()]
        );
        let by_name = lib
            .list(&ListQuery {
                sort: SortBy::Name,
                ..ListQuery::default()
            })
            .unwrap();
        assert_eq!(by_name[0].meta.nickname, "Manhã"); // "manhã" < "porto" < "tarde"
        assert_eq!(by_name[1].meta.start_label, "Porto");
        // As mais recentes: só as pedidas.
        assert_eq!(lib.recent(2).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn excluir_so_desativa_restaurar_volta_e_otimizar_apaga_de_vez() {
        let dir = temp_dir("otimiza");
        let lib = Library::open(&dir).unwrap();
        let jpeg = {
            let rgb = vec![200u8; 64 * 48 * 3];
            let mut out = Vec::new();
            jpeg_encoder::Encoder::new(&mut out, 80)
                .encode(&rgb, 64, 48, jpeg_encoder::ColorType::Rgb)
                .unwrap();
            out
        };
        let keep = lib
            .save(None, &meta("Fica", "A", "B", 1, 100.0), &json!({}), Some(&jpeg))
            .unwrap();
        let gone = lib
            .save(None, &meta("Vai", "C", "D", 1, 100.0), &json!({}), Some(&jpeg))
            .unwrap();
        assert!(keep.has_map && gone.has_map);
        assert!(dir.join(MAPS_DIR).join(format!("{}.jxl", gone.id)).is_file());
        // Excluir: some da lista, mas continua no banco e o mapa continua no disco.
        assert!(lib.set_enabled(&gone.id, false).unwrap());
        assert_eq!(lib.list(&ListQuery::default()).unwrap().len(), 1);
        assert_eq!(
            lib.list(&ListQuery {
                trash: true,
                ..ListQuery::default()
            })
            .unwrap()
            .len(),
            1
        );
        let stats = lib.stats().unwrap();
        assert_eq!((stats.active, stats.trash), (1, 1));
        assert!(stats.reclaimable_bytes > 0 && stats.maps_bytes > stats.reclaimable_bytes);
        assert!(lib.get(&gone.id).unwrap().is_some());
        // Restaurar traz de volta.
        lib.set_enabled(&gone.id, true).unwrap();
        assert_eq!(lib.list(&ListQuery::default()).unwrap().len(), 2);
        lib.set_enabled(&gone.id, false).unwrap();
        // Um mapa solto (sem rota) também é limpo.
        std::fs::write(dir.join(MAPS_DIR).join("solto.jxl"), b"x").unwrap();
        let result = lib.optimize().unwrap();
        assert_eq!(result.routes_removed, 1);
        assert_eq!(result.maps_removed, 2);
        assert!(result.bytes_freed > 0);
        assert!(lib.get(&gone.id).unwrap().is_none());
        assert!(!dir.join(MAPS_DIR).join(format!("{}.jxl", gone.id)).exists());
        assert!(dir.join(MAPS_DIR).join(format!("{}.jxl", keep.id)).is_file());
        assert_eq!(lib.stats().unwrap().trash, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mapa_salvo_volta_como_jpeg_e_so_a_rota_que_tem() {
        let dir = temp_dir("mapa");
        let lib = Library::open(&dir).unwrap();
        let rgb: Vec<u8> = (0..120 * 90 * 3).map(|i| (i % 251) as u8).collect();
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 85)
            .encode(&rgb, 120, 90, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        let with = lib
            .save(None, &meta("c", "A", "B", 1, 1.0), &json!({}), Some(&jpeg))
            .unwrap();
        let without = lib
            .save(None, &meta("s", "A", "B", 1, 1.0), &json!({}), None)
            .unwrap();
        let back = lib.map_jpeg(&with.id).unwrap().unwrap();
        assert_eq!(&back[..2], &[0xff, 0xd8]);
        assert!(lib.map_jpeg(&without.id).unwrap().is_none());
        // Salvar de novo sem captura mantém o mapa que já existia.
        let again = lib
            .save(Some(&with.id), &meta("c", "A", "B", 1, 1.0), &json!({}), None)
            .unwrap();
        assert!(again.has_map && lib.map_jpeg(&with.id).unwrap().is_some());
        // Captura inválida: erro, e a rota não é perdida.
        assert!(lib
            .save(
                Some(&with.id),
                &meta("c", "A", "B", 1, 1.0),
                &json!({}),
                Some(b"lixo")
            )
            .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apelido_e_favorita_atualizam_a_busca() {
        let dir = temp_dir("meta");
        let lib = Library::open(&dir).unwrap();
        let r = lib
            .save(None, &meta("", "Lisboa", "Belém", 1, 1.0), &json!({}), None)
            .unwrap();
        assert!(lib
            .list(&ListQuery {
                text: "viagem de sexta".into(),
                ..ListQuery::default()
            })
            .unwrap()
            .is_empty());
        assert!(lib.set_meta(&r.id, "Viagem de Sexta", true).unwrap());
        let found = lib
            .list(&ListQuery {
                text: "sexta".into(),
                ..ListQuery::default()
            })
            .unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].meta.favorite);
        assert!(!lib.set_meta("nao-existe", "x", false).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn copiar_para_outra_pasta_leva_banco_e_mapas() {
        let from = temp_dir("origem");
        let to = temp_dir("destino");
        {
            let lib = Library::open(&from).unwrap();
            let rgb = vec![90u8; 64 * 64 * 3];
            let mut jpeg = Vec::new();
            jpeg_encoder::Encoder::new(&mut jpeg, 80)
                .encode(&rgb, 64, 64, jpeg_encoder::ColorType::Rgb)
                .unwrap();
            lib.save(
                None,
                &meta("x", "A", "B", 1, 1.0),
                &json!({ "k": 1 }),
                Some(&jpeg),
            )
            .unwrap();
        }
        copy_library(&from, &to).unwrap();
        let lib = Library::open(&to).unwrap();
        let list = lib.list(&ListQuery::default()).unwrap();
        assert_eq!(list.len(), 1);
        assert!(lib.map_jpeg(&list[0].id).unwrap().is_some());
        // Destino que já tem banco: recusa (não mistura).
        assert!(copy_library(&from, &to).is_err());
        let _ = std::fs::remove_dir_all(from);
        let _ = std::fs::remove_dir_all(to);
    }

    #[test]
    fn pasta_da_biblioteca_escolhida_padrao_e_validacao() {
        let base = temp_dir("pasta");
        std::fs::create_dir_all(&base).unwrap();
        let pointer = base.join("config").join(POINTER_FILE);
        assert_eq!(read_pointer(&pointer), None);
        let chosen = base.join("minha pasta");
        write_pointer(&pointer, &chosen).unwrap();
        assert_eq!(read_pointer(&pointer), Some(chosen.clone()));
        // Ordem: a escolhida; Documentos/Routes Planner; dados do app.
        let docs = Some(PathBuf::from("/docs"));
        let data = Some(PathBuf::from("/data"));
        assert_eq!(
            choose_dir(Some(chosen.clone()), docs.clone(), data.clone()),
            chosen
        );
        assert_eq!(
            choose_dir(None, docs.clone(), data.clone()),
            PathBuf::from("/docs").join(DEFAULT_FOLDER)
        );
        assert_eq!(
            choose_dir(None, None, data),
            PathBuf::from("/data").join("biblioteca")
        );
        // Arquivo de configuração quebrado ou com caminho relativo: ignora.
        std::fs::write(&pointer, "{ não é json").unwrap();
        assert_eq!(read_pointer(&pointer), None);
        std::fs::write(&pointer, r#"{"dataDir":"relativo/pasta"}"#).unwrap();
        assert_eq!(read_pointer(&pointer), None);
        // Validação: cria e testa a escrita; recusa caminho relativo e raiz do disco.
        assert!(validate_dir(&chosen).is_ok() && chosen.is_dir());
        assert!(!chosen.join(".teste-escrita").exists());
        assert!(validate_dir(Path::new("relativo")).is_err());
        let root = base.ancestors().last().unwrap().to_path_buf();
        assert!(validate_dir(&root).is_err());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn preferencias_da_tela_ficam_no_banco() {
        let dir = temp_dir("preferencias");
        let lib = Library::open(&dir).unwrap();
        assert_eq!(lib.ui_value("app_settings").unwrap(), None);
        lib.set_ui_value("app_settings", r#"{"a":1}"#).unwrap();
        lib.set_ui_value("app_settings", r#"{"a":2}"#).unwrap();
        assert_eq!(lib.ui_value("app_settings").unwrap().as_deref(), Some(r#"{"a":2}"#));
        assert!(lib.set_ui_value("outra", "{}").is_err());
        assert!(lib.set_ui_value("app_settings", "não é json").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rota_grande_demais_e_recusada() {
        let dir = temp_dir("grande");
        let lib = Library::open(&dir).unwrap();
        let big = json!({ "x": "a".repeat(MAX_DATA_BYTES + 1) });
        assert!(lib.save(None, &meta("g", "A", "B", 1, 1.0), &big, None).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ids_novos_sao_unicos_e_seguros() {
        let ids: Vec<String> = (0..50).map(|_| new_id()).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 50);
        assert!(ids.iter().all(|i| valid_id(i)));
    }

    #[test]
    fn memoriza_e_restaura_o_estado_da_janela_do_gestor() {
        let dir = temp_dir("janela");
        {
            let lib = Library::open(&dir).unwrap();
            assert_eq!(lib.manager_window().unwrap(), ManagerWindowState::default());
            // Compatibilidade com JSON antigo (sem groupBy e viewMode): cai nos padrões Date e Thumbnails.
            lib.lock()
                .unwrap()
                .execute(
                    "INSERT INTO ui_settings (key, value) VALUES (?1, ?2)",
                    params![
                        Library::MANAGER_WINDOW_KEY,
                        r#"{"pinned":true,"maximized":false,"x":100,"y":60,"width":900,"height":600}"#
                    ],
                )
                .unwrap();
            let legacy = lib.manager_window().unwrap();
            assert_eq!(legacy.group_by, GroupBy::Date);
            assert_eq!(legacy.view_mode, ViewMode::Thumbnails);

            lib.save_manager_window(&ManagerWindowState {
                pinned: true,
                maximized: false,
                x: Some(120.0),
                y: Some(80.0),
                width: Some(960.0),
                height: Some(640.0),
                group_by: GroupBy::Region,
                view_mode: ViewMode::Details,
            })
            .unwrap();
        }
        // Reabrindo o banco na sessão seguinte, tudo continua lá.
        let lib = Library::open(&dir).unwrap();
        assert_eq!(
            lib.manager_window().unwrap(),
            ManagerWindowState {
                pinned: true,
                maximized: false,
                x: Some(120.0),
                y: Some(80.0),
                width: Some(960.0),
                height: Some(640.0),
                group_by: GroupBy::Region,
                view_mode: ViewMode::Details,
            }
        );
        // Números inválidos (NaN) ou minúsculos são saneados.
        lib.save_manager_window(&ManagerWindowState {
            pinned: false,
            maximized: true,
            x: Some(f64::NAN),
            y: Some(-20.0),
            width: Some(50.0),
            height: Some(700.0),
            group_by: GroupBy::Duration,
            view_mode: ViewMode::List,
        })
        .unwrap();
        let got = lib.manager_window().unwrap();
        assert!(!got.pinned && got.maximized);
        assert_eq!(got.x, None);
        assert_eq!(got.y, Some(-20.0));
        assert_eq!(got.width, Some(320.0));
        assert_eq!(got.height, Some(700.0));
        assert_eq!(got.group_by, GroupBy::Duration);
        assert_eq!(got.view_mode, ViewMode::List);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extrai_regiao_de_rotulos_variados_e_ignora_coordenadas() {
        let mut m = meta("", "Avenida Paulista, 1000, Bela Vista, São Paulo, SP, Brasil", "", 1, 600.0);
        assert_eq!(extract_region(&m).as_deref(), Some("São Paulo"));

        m.start_label = "Rua das Flores, 45 - Centro, Curitiba - PR".into();
        assert_eq!(extract_region(&m).as_deref(), Some("Curitiba"));

        m.start_label = "Praça do Comércio, Lisboa, Portugal".into();
        assert_eq!(extract_region(&m).as_deref(), Some("Lisboa"));

        // Origem só com coordenadas cai na região da parada ou do destino.
        m.start_label = "-23.550500, -46.633300".into();
        m.end_label = "Aeroporto, Campinas".into();
        assert_eq!(extract_region(&m).as_deref(), Some("Campinas"));

        // Quando todos os pontos são apenas coordenadas, fica None ("Sem região").
        m.end_label.clear();
        m.place_labels = vec!["-23.550500, -46.633300".into(), "38.7223, -9.1393".into()];
        assert_eq!(extract_region(&m), None);
    }

    #[test]
    fn agrupa_rotas_por_data_tempo_distancia_regiao_paradas_e_tipo() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));

        // 2026-11-27 15:00 UTC (12:00 em UTC-3)
        let day_ms: i64 = 86_400_000;
        let now_ms: i64 = 20_784 * day_ms + 15 * 3_600_000;
        assert_eq!(civil_from_days(20_784), (2026, 11, 27));

        let make_row = |id: &str, updated_at: i64, start: &str, end: &str, stops: u32, secs: f64, meters: f64, round: bool| {
            let mut m = meta(id, start, end, stops, secs);
            m.round_trip = round;
            m.total_meters = meters;
            m.place_labels = vec![start.into()];
            RouteSummary {
                id: id.into(),
                created_at: updated_at,
                updated_at,
                enabled: true,
                has_map: false,
                region: extract_region(&m),
                meta: m,
            }
        };

        let rows = vec![
            make_row("r1", now_ms - 3_600_000, "Rua A, São Paulo - SP", "", 2, 1_200.0, 8_000.0, true),
            make_row("r2", now_ms - day_ms, "Rua B, sao paulo", "Av. C, São Paulo", 5, 5_400.0, 45_000.0, false),
            make_row("r3", now_ms - 4 * day_ms, "Praça, Lisboa", "Belém, Lisboa", 0, 900.0, 4_000.0, false),
            make_row("r4", now_ms - 15 * day_ms, "Porto", "", 10, 18_000.0, 350_000.0, true),
            make_row("r5", now_ms - 60 * day_ms, "-23.5, -46.6", "-23.6, -46.7", 1, 2_400.0, 20_000.0, false),
        ];

        // 1. Por data (padrão, mais recentes primeiro, fuso UTC-3 = -180 min)
        let by_date = group_routes(rows.clone(), GroupBy::Date, SortBy::Updated, true, now_ms, -180);
        assert_eq!(by_date.len(), 5);
        assert_eq!(by_date[0].key, GroupKey::DateBucket { bucket: DateBucket::Today });
        assert_eq!(by_date[1].key, GroupKey::DateBucket { bucket: DateBucket::Yesterday });
        assert_eq!(by_date[2].key, GroupKey::DateBucket { bucket: DateBucket::Last7Days });
        assert_eq!(by_date[3].key, GroupKey::DateBucket { bucket: DateBucket::ThisMonth });
        assert_eq!(by_date[4].key, GroupKey::DateMonth { year: 2026, month: 9 });

        // 2. Por região: "São Paulo - SP" e "sao paulo" juntam-se no mesmo grupo; sem região vai por último.
        let by_region = group_routes(rows.clone(), GroupBy::Region, SortBy::Updated, true, now_ms, -180);
        let reg_ids: Vec<&str> = by_region.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(reg_ids, ["reg:lisboa", "reg:porto", "reg:sao paulo", "reg:_none"]);
        assert_eq!(by_region[2].items.len(), 2);

        // 3. Por tempo (crescente por padrão; decrescente quando ordenado por tempo decrescente).
        let by_dur = group_routes(rows.clone(), GroupBy::Duration, SortBy::Duration, true, now_ms, 0);
        assert_eq!(by_dur.first().unwrap().key, GroupKey::DurationBucket { bucket: DurationBucket::Over4h });
        assert_eq!(by_dur.last().unwrap().key, GroupKey::DurationBucket { bucket: DurationBucket::UpTo30m });

        // 4. Por distância, paradas, tipo e sem agrupamento.
        let by_dist = group_routes(rows.clone(), GroupBy::Distance, SortBy::Updated, true, now_ms, 0);
        assert_eq!(by_dist.len(), 4);
        let by_stops = group_routes(rows.clone(), GroupBy::Stops, SortBy::Updated, true, now_ms, 0);
        assert_eq!(by_stops.len(), 4);
        let by_type = group_routes(rows.clone(), GroupBy::RouteType, SortBy::Updated, true, now_ms, 0);
        assert_eq!(by_type.len(), 2);
        let flat = group_routes(rows, GroupBy::None, SortBy::Updated, true, now_ms, 0);
        assert_eq!(flat.len(), 1);
        assert_eq!(flat[0].key, GroupKey::All);
        assert_eq!(flat[0].items.len(), 5);
    }
}
