pub mod db;
pub mod models;
pub mod providers;

use db::Database;
use providers::build_http_client;
use reqwest::Client;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

static DATA_ROOT: OnceLock<PathBuf> = OnceLock::new();

pub fn set_android_data_root(path: PathBuf) {
    let _ = std::fs::create_dir_all(&path);
    let _ = DATA_ROOT.set(path);
}

pub fn android_data_root() -> PathBuf {
    DATA_ROOT
        .get()
        .cloned()
        .unwrap_or_else(|| std::env::temp_dir().join("cosmos"))
}

pub struct AppState {
    pub db: Database,
    pub http: Client,
    pub db_path: PathBuf,
    pub downloads_dir: PathBuf,
}

impl AppState {
    pub fn init(rt: &tokio::runtime::Runtime) -> Result<Arc<Self>, String> {
        let root = android_data_root();
        let db_path = root.join("cosmos.db");
        let downloads_dir = root.join("downloads");
        let _ = std::fs::create_dir_all(&root);
        let _ = std::fs::create_dir_all(&downloads_dir);

        let db = Database::open(&db_path).map_err(|e| format!("DB error: {}", e))?;
        let http = build_http_client();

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
