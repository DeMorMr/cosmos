use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Disk-backed async cover image cache.
/// GPUI loads images directly from local disk paths (`img(path)`) so we don't duplicate
/// raw encoded bytes in RAM.
#[derive(Clone)]
pub struct ImageCache {
    dir: Arc<parking_lot::RwLock<PathBuf>>,
    http: Client,
    in_flight: Arc<Mutex<HashSet<String>>>,
    failed: Arc<Mutex<HashSet<String>>>,
    /// In-memory URL -> cached local path (or None) so `render()` does ZERO stat() syscalls at 180 Hz!
    mem_cache: Arc<Mutex<HashMap<String, Option<PathBuf>>>>,
}

const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const MAX_CACHE_BYTES: u64 = 200 * 1024 * 1024;

fn is_image_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) // JPEG
        || bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) // PNG
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP") // WebP
}

fn cleanup_cover_cache_dir(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let mut total_bytes: u64 = 0;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("tmp") {
            let _ = std::fs::remove_file(&p);
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let len = meta.len();
                total_bytes += len;
                let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                files.push((mtime, len, p));
            }
        }
    }
    if total_bytes > MAX_CACHE_BYTES {
        files.sort_by_key(|(t, _, _)| *t);
        for (_, len, p) in files {
            if total_bytes <= MAX_CACHE_BYTES * 3 / 4 {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                total_bytes = total_bytes.saturating_sub(len);
            }
        }
    }
}

impl ImageCache {
    pub fn new(http: Client, initial_dir: Option<PathBuf>) -> Self {
        let dir = initial_dir
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(resolve_cache_dir);
        let _ = std::fs::create_dir_all(&dir);
        let dir_bg = dir.clone();
        std::thread::Builder::new()
            .name("cosmos-cache-gc".to_string())
            .spawn(move || cleanup_cover_cache_dir(&dir_bg))
            .ok();
        Self {
            dir: Arc::new(parking_lot::RwLock::new(dir)),
            http,
            in_flight: Arc::new(Mutex::new(HashSet::new())),
            failed: Arc::new(Mutex::new(HashSet::new())),
            mem_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.dir.read().clone()
    }

    pub fn set_cache_dir(&self, new_dir: PathBuf) -> Result<(), String> {
        std::fs::create_dir_all(&new_dir)
            .map_err(|e| format!("Не удалось создать папку: {}", e))?;
        *self.dir.write() = new_dir;
        if let Ok(mut cache) = self.mem_cache.lock() {
            cache.clear();
        }
        Ok(())
    }

    fn key_for_url(url: &str) -> String {
        // Stable FNV-1a 64-bit hash to keep filenames short and filesystem-safe.
        let mut h: u64 = 0xcbf29ce484222325;
        for b in url.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("{:016x}", h)
    }

    fn ext_for_url(url: &str) -> &'static str {
        let clean = url.split('?').next().unwrap_or(url).to_lowercase();
        if clean.ends_with(".png") {
            "png"
        } else if clean.ends_with(".webp") {
            "webp"
        } else {
            "jpg"
        }
    }

    pub fn path_if_cached(&self, url: &str) -> Option<PathBuf> {
        let url = url.trim();
        if url.is_empty() {
            return None;
        }
        if let Ok(cache) = self.mem_cache.lock() {
            if let Some(entry) = cache.get(url) {
                return entry.clone();
            }
        }
        let cur_dir = self.dir.read().clone();
        let resolved = if !url.starts_with("https://") && !url.starts_with("http://") {
            let p = PathBuf::from(url);
            if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                None
            } else if p.starts_with(&cur_dir) && p.is_file() {
                Some(p)
            } else {
                None
            }
        } else if url.starts_with("https://") {
            let key = Self::key_for_url(url);
            let path = cur_dir.join(format!("{}.{}", key, Self::ext_for_url(url)));
            if path.exists() { Some(path) } else { None }
        } else {
            None
        };
        if let Ok(mut cache) = self.mem_cache.lock() {
            if cache.len() > 2500 {
                cache.clear();
            }
            cache.insert(url.to_string(), resolved.clone());
        }
        resolved
    }

    /// Ensures the cover is fetched asynchronously. Calls `on_ready` when a new file lands on disk.
    pub fn request_fetch(
        &self,
        rt: &tokio::runtime::Runtime,
        url: String,
        on_ready: impl FnOnce(String, PathBuf) + Send + 'static,
    ) {
        let url = url.trim().to_string();
        if url.is_empty() || !url.starts_with("https://") {
            return;
        }
        if self.path_if_cached(&url).is_some() {
            return;
        }
        {
            if let Ok(f) = self.failed.lock() {
                if f.contains(&url) {
                    return;
                }
            }
            if let Ok(mut inf) = self.in_flight.lock() {
                if !inf.insert(url.clone()) {
                    return;
                }
            }
        }

        let http = self.http.clone();
        let dir = self.dir.read().clone();
        let in_flight = self.in_flight.clone();
        let failed = self.failed.clone();
        let mem_cache = self.mem_cache.clone();
        let key = Self::key_for_url(&url);
        let ext = Self::ext_for_url(&url);
        let final_path = dir.join(format!("{}.{}", key, ext));

        rt.spawn(async move {
            let mut candidates = vec![url.clone()];
            if url.contains("sndcdn.com") {
                if url.contains("-t500x500.") {
                    candidates.push(url.replace("-t500x500.", "-large."));
                    candidates.push(url.replace("-t500x500.", "-t300x300."));
                } else if url.contains("-t200x200.") {
                    candidates.push(url.replace("-t200x200.", "-large."));
                }
            }
            let mut ok = false;
            for cand_url in candidates {
                if let Ok(resp) = http.get(&cand_url).send().await {
                    if resp.status().is_success()
                        && resp.content_length().unwrap_or(0) <= MAX_IMAGE_BYTES as u64
                    {
                        if let Ok(bytes) = resp.bytes().await {
                            if bytes.len() > 64
                                && bytes.len() <= MAX_IMAGE_BYTES
                                && is_image_magic(&bytes)
                            {
                                let tmp_path = dir.join(format!("{}.{}.tmp", key, ext));
                                if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
                                    if tokio::fs::rename(&tmp_path, &final_path).await.is_ok() {
                                        ok = true;
                                        break;
                                    } else {
                                        let _ = tokio::fs::remove_file(&tmp_path).await;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if let Ok(mut inf) = in_flight.lock() {
                inf.remove(&url);
            }
            if ok {
                if let Ok(mut cache) = mem_cache.lock() {
                    cache.insert(url.clone(), Some(final_path.clone()));
                }
                on_ready(url, final_path);
            } else if let Ok(mut f) = failed.lock() {
                if f.len() > 500 {
                    f.clear();
                }
                f.insert(url);
            }
        });
    }
}

fn resolve_cache_dir() -> PathBuf {
    let local = PathBuf::from(r"E:\cosmos\cosmos-gpui\cache\covers");
    if PathBuf::from(r"E:\cosmos").exists() {
        return local;
    }
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cosmos-gpui")
        .join("covers")
}

/// Prefer smaller SoundCloud artwork thumbnails for lists to save GPU texture memory & bandwidth.
pub fn thumb_url(url: &str) -> String {
    let url = if let Some(rest) = url.strip_prefix("http://") {
        format!("https://{}", rest)
    } else {
        url.to_string()
    };
    if url.contains("sndcdn.com") {
        url.replace("-t500x500.", "-t200x200.")
            .replace("-original.", "-t200x200.")
            .replace("-t300x300.", "-t200x200.")
    } else {
        url
    }
}

pub fn hero_url(url: &str) -> String {
    let url = if let Some(rest) = url.strip_prefix("http://") {
        format!("https://{}", rest)
    } else {
        url.to_string()
    };
    if url.contains("sndcdn.com") {
        url.replace("-large.", "-t500x500.")
            .replace("-t200x200.", "-t500x500.")
    } else {
        url
    }
}
