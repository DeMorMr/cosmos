pub mod db;
pub mod models;
pub mod providers;

use db::Database;
use parking_lot::RwLock;
use providers::build_http_client;
use reqwest::Client;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct AppState {
    pub db: Database,
    pub http: Client,
    pub db_path: PathBuf,
    downloads_dir: RwLock<PathBuf>,
}

impl AppState {
    pub fn init(rt: &tokio::runtime::Runtime) -> Result<Arc<Self>, String> {
        let db_path = resolve_db_path();
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let db = Database::open(&db_path).map_err(|e| format!("DB error: {}", e))?;
        let saved = db.get_settings().unwrap_or_default();
        let downloads_dir = if !saved.download_dir.trim().is_empty() {
            PathBuf::from(saved.download_dir.trim())
        } else {
            resolve_downloads_dir()
        };
        let _ = std::fs::create_dir_all(&downloads_dir);
        let http = build_http_client();

        // Hydrate cached SoundCloud client_id from SQLite immediately so first request is fast.
        if let Some(cid) = db.get_kv("sc_client_id") {
            let cid = cid.trim().to_string();
            if !cid.is_empty() {
                rt.block_on(providers::soundcloud::seed_client_id(cid));
            }
        }

        let state = Arc::new(Self {
            db,
            http,
            db_path,
            downloads_dir: RwLock::new(downloads_dir),
        });

        // Refresh client_id in background and persist if changed.
        let s = state.clone();
        rt.spawn(async move {
            if let Some(cid) = providers::soundcloud::get_client_id(&s.http).await {
                if !cid.is_empty() {
                    s.db.set_kv("sc_client_id", &cid);
                }
            }
        });

        Ok(state)
    }

    pub fn current_downloads_dir(&self) -> PathBuf {
        self.downloads_dir.read().clone()
    }

    pub fn set_downloads_dir(&self, path: PathBuf) -> Result<(), String> {
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("Не удалось создать папку: {}", e))?;
        *self.downloads_dir.write() = path;
        Ok(())
    }
}

pub fn db_location_pointer_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("cosmos").join("db-location.txt"))
}

pub fn save_db_location_override(target_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(target_dir)
        .map_err(|e| format!("Не удалось создать папку: {}", e))?;
    let target_db = target_dir.join("cosmos.db");
    let ptr = db_location_pointer_path()
        .ok_or_else(|| "Не найдена папка AppData".to_string())?;
    if let Some(parent) = ptr.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку настроек: {}", e))?;
    }
    std::fs::write(&ptr, target_db.to_string_lossy().as_bytes())
        .map_err(|e| format!("Не удалось сохранить путь к БД: {}", e))?;
    Ok(target_db)
}

pub fn resolve_db_path() -> PathBuf {
    if let Some(ptr) = db_location_pointer_path() {
        if let Ok(raw) = std::fs::read_to_string(&ptr) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    let primary = PathBuf::from(r"E:\cosmos\cosmos.db");
    if primary.exists() {
        return primary;
    }
    if let Some(app_data) = dirs::data_dir() {
        let candidate = app_data.join("cosmos").join("cosmos.db");
        if candidate.exists() {
            return candidate;
        }
    }
    if PathBuf::from(r"E:\cosmos").exists() {
        return primary;
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cosmos")
        .join("cosmos.db")
}

pub fn resolve_downloads_dir() -> PathBuf {
    let primary = PathBuf::from(r"E:\cosmos\downloads");
    if primary.exists() || PathBuf::from(r"E:\cosmos").exists() {
        return primary;
    }
    dirs::audio_dir()
        .or_else(dirs::download_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Cosmos")
}
