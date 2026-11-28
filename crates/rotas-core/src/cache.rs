//! Cache local. Duas implementações: memória (LRU) e SQLite (em disco, para
//! sobreviver ao fechamento do app). Os valores são texto (JSON).
//! Port de `src/lib/server/cache.ts` do site; no app não há Redis remoto.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde::Serialize;

pub trait Cache: Send + Sync {
    fn get_raw(&self, key: &str) -> Option<String>;
    fn set_raw(&self, key: &str, value: String, ttl: Duration);
}

/// Atalhos que (de)serializam em JSON.
pub trait CacheExt: Cache {
    fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_str(&self.get_raw(key)?).ok()
    }

    fn set<T: Serialize>(&self, key: &str, value: &T, ttl: Duration) {
        if let Ok(json) = serde_json::to_string(value) {
            self.set_raw(key, json, ttl);
        }
    }
}

impl<C: Cache + ?Sized> CacheExt for C {}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

struct Entry {
    value: String,
    expires_at: i64,
    /// Contador de uso, para tirar o menos usado recentemente.
    used: u64,
}

struct MemoryState {
    entries: HashMap<String, Entry>,
    tick: u64,
}

pub struct MemoryCache {
    max_entries: usize,
    now: Box<dyn Fn() -> i64 + Send + Sync>,
    state: Mutex<MemoryState>,
}

impl MemoryCache {
    pub fn new(max_entries: usize) -> Self {
        Self::with_clock(max_entries, now_ms)
    }

    pub fn with_clock(max_entries: usize, now: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        Self {
            max_entries,
            now: Box::new(now),
            state: Mutex::new(MemoryState {
                entries: HashMap::new(),
                tick: 0,
            }),
        }
    }

    pub fn len(&self) -> usize {
        self.state.lock().expect("cache").entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Cache for MemoryCache {
    fn get_raw(&self, key: &str) -> Option<String> {
        let now = (self.now)();
        let mut state = self.state.lock().expect("cache");
        state.tick += 1;
        let tick = state.tick;
        let entry = state.entries.get_mut(key)?;
        if entry.expires_at <= now {
            state.entries.remove(key);
            return None;
        }
        entry.used = tick;
        Some(entry.value.clone())
    }

    fn set_raw(&self, key: &str, value: String, ttl: Duration) {
        let expires_at = (self.now)() + ttl.as_millis() as i64;
        let mut state = self.state.lock().expect("cache");
        state.tick += 1;
        let used = state.tick;
        state.entries.insert(
            key.to_owned(),
            Entry {
                value,
                expires_at,
                used,
            },
        );
        while state.entries.len() > self.max_entries {
            let Some(oldest) = state
                .entries
                .iter()
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            state.entries.remove(&oldest);
        }
    }
}

/// Cache em disco (SQLite). Uma falha de disco nunca derruba a chamada: o
/// cache é só um atalho, então leitura que falha vira "não achei" e escrita
/// que falha é ignorada.
pub struct SqliteCache {
    conn: Mutex<Connection>,
    now: Box<dyn Fn() -> i64 + Send + Sync>,
}

impl SqliteCache {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS cache (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                expires_at INTEGER NOT NULL
            );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
            now: Box::new(now_ms),
        })
    }

    #[cfg(test)]
    fn with_clock(mut self, now: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.now = Box::new(now);
        self
    }

    /// Apaga o que já venceu.
    pub fn purge_expired(&self) {
        let now = (self.now)();
        let conn = self.conn.lock().expect("cache");
        let _ = conn.execute("DELETE FROM cache WHERE expires_at <= ?1", params![now]);
    }
}

impl Cache for SqliteCache {
    fn get_raw(&self, key: &str) -> Option<String> {
        let now = (self.now)();
        let conn = self.conn.lock().expect("cache");
        conn.query_row(
            "SELECT value FROM cache WHERE key = ?1 AND expires_at > ?2",
            params![key, now],
            |row| row.get(0),
        )
        .ok()
    }

    fn set_raw(&self, key: &str, value: String, ttl: Duration) {
        let expires_at = (self.now)() + ttl.as_millis() as i64;
        let conn = self.conn.lock().expect("cache");
        let _ = conn.execute(
            "INSERT INTO cache (key, value, expires_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, expires_at = excluded.expires_at",
            params![key, value, expires_at],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;

    fn clock() -> (Arc<AtomicI64>, impl Fn() -> i64 + Send + Sync + 'static) {
        let t = Arc::new(AtomicI64::new(1_000));
        let t2 = t.clone();
        (t, move || t2.load(Ordering::SeqCst))
    }

    #[test]
    fn memoria_guarda_e_vence() {
        let (t, now) = clock();
        let cache = MemoryCache::with_clock(10, now);
        cache.set("a", &vec![1, 2, 3], Duration::from_secs(10));
        assert_eq!(cache.get::<Vec<i32>>("a"), Some(vec![1, 2, 3]));
        t.fetch_add(10_001, Ordering::SeqCst);
        assert_eq!(cache.get::<Vec<i32>>("a"), None);
        assert!(cache.is_empty());
    }

    #[test]
    fn memoria_tira_o_menos_usado() {
        let (_, now) = clock();
        let cache = MemoryCache::with_clock(2, now);
        cache.set("a", &1, Duration::from_secs(60));
        cache.set("b", &2, Duration::from_secs(60));
        assert_eq!(cache.get::<i32>("a"), Some(1)); // "a" passa a ser o mais recente
        cache.set("c", &3, Duration::from_secs(60)); // "b" sai
        assert_eq!(cache.get::<i32>("b"), None);
        assert_eq!(cache.get::<i32>("a"), Some(1));
        assert_eq!(cache.get::<i32>("c"), Some(3));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn sqlite_guarda_sobrescreve_e_vence() {
        let (t, now) = clock();
        let cache = SqliteCache::in_memory().unwrap().with_clock(now);
        cache.set("k", &"um", Duration::from_secs(5));
        cache.set("k", &"dois", Duration::from_secs(5));
        assert_eq!(cache.get::<String>("k").as_deref(), Some("dois"));
        t.fetch_add(5_001, Ordering::SeqCst);
        assert_eq!(cache.get::<String>("k"), None);
        cache.purge_expired();
    }

    #[test]
    fn valor_de_outro_tipo_vira_nao_achei() {
        let cache = MemoryCache::new(4);
        cache.set("k", &"texto", Duration::from_secs(5));
        assert_eq!(cache.get::<Vec<i32>>("k"), None);
    }
}
