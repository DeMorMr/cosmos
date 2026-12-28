pub mod db;
pub mod models;
pub mod providers;

use db::Database;
use providers::build_http_client;
use reqwest::Client;
use std::path::PathBuf;
use std::sync::Arc;

pub struct AppState {
    pub db: Database,
    pub http: Client,
    pub db_path: PathBuf,
    pub downloads_dir: PathBuf,
}

impl AppState {
    pub fn init(rt: &tokio::runtime::Runtime) -> Result<Arc<Self>, String> {
        let db_path = resolve_db_path();
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let downloads_dir = resolve_downloads_dir();
        let _ = std::fs::create_dir_all(&downloads_dir);

        let db = Database::open(&db_path).map_err(|e| format!("DB error: {}", e))?;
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
            downloads_dir,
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
}

pub fn resolve_db_path() -> PathBuf {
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
