use futures_util::StreamExt;
use reqwest::Client;
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub notes: String,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub is_newer: bool,
}

#[derive(Debug, Clone)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate(String),
    Available(ReleaseInfo),
    Downloading { version: String, progress: f32 },
    Installing(String),
    Error(String),
}

const MAX_UPDATE_BYTES: u64 = 150 * 1024 * 1024;
const MIN_UPDATE_BYTES: usize = 64 * 1024;

fn is_valid_pe_exe(path: &std::path::Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(meta) = f.metadata() else {
        return false;
    };
    if meta.len() < MIN_UPDATE_BYTES as u64 || meta.len() > MAX_UPDATE_BYTES {
        return false;
    }
    let mut hdr = [0u8; 64];
    if f.read_exact(&mut hdr).is_err() || &hdr[0..2] != b"MZ" {
        return false;
    }
    let pe_off = u32::from_le_bytes([hdr[60], hdr[61], hdr[62], hdr[63]]) as u64;
    if pe_off < 64 || pe_off + 4 > meta.len() {
        return false;
    }
    use std::io::{Seek, SeekFrom};
    if f.seek(SeekFrom::Start(pe_off)).is_err() {
        return false;
    }
    let mut sig = [0u8; 4];
    f.read_exact(&mut sig).is_ok() && &sig == b"PE\0\0"
}

fn normalize_repo(raw: &str) -> Option<String> {
    let s = raw
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_end_matches(".git")
        .trim_matches('/');
    let mut parts = s.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if parts.next().is_some() || owner.is_empty() || repo.is_empty() {
        return None;
    }
    let valid_part = |p: &str| {
        p.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    };
    if !valid_part(owner) || !valid_part(repo) {
        return None;
    }
    Some(format!("{}/{}", owner, repo))
}

fn parse_semver(v: &str) -> (u64, u64, u64) {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut it = core.split('.').map(|s| s.parse::<u64>().unwrap_or(0));
    (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    )
}

pub fn is_version_newer(candidate: &str, current: &str) -> bool {
    parse_semver(candidate) > parse_semver(current)
}

pub async fn check_latest_release(http: &Client, repo_input: &str) -> Result<ReleaseInfo, String> {
    let repo = normalize_repo(repo_input)
        .ok_or_else(|| "Укажи репозиторий в формате owner/repo".to_string())?;
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    let resp = http
        .get(&url)
        .header(
            "User-Agent",
            format!("CosmosMusicPlayer/{}", CURRENT_VERSION),
        )
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Сеть недоступна: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Err("Релизы не найдены (проверь owner/repo)".to_string());
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub API: HTTP {}", resp.status().as_u16()));
    }
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Ошибка JSON: {}", e))?;

    let tag_name = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let version = tag_name.trim_start_matches(['v', 'V']).to_string();
    let notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .lines()
        .take(8)
        .collect::<Vec<_>>()
        .join("\n");
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut asset_name = None;
    let mut asset_url = None;
    let mut asset_size = 0u64;
    if let Some(assets) = json.get("assets").and_then(|a| a.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let dl = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let nl = name.to_lowercase();
            let safe_url = dl.starts_with("https://github.com/")
                || dl.starts_with("https://objects.githubusercontent.com/");
            if safe_url && nl.ends_with(".exe") {
                asset_name = Some(name.to_string());
                asset_url = Some(dl.to_string());
                asset_size = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                break;
            }
        }
    }

    let is_newer = is_version_newer(&version, CURRENT_VERSION);
    Ok(ReleaseInfo {
        version,
        tag_name,
        notes,
        html_url,
        asset_name,
        asset_url,
        asset_size,
        is_newer,
    })
}

/// Downloads a Windows `.exe` release asset into `%TEMP%\cosmos-update\` and spawns a safe
/// PowerShell trampoline that waits for the current PID to exit, swaps the binary, and relaunches it.
pub async fn download_and_install_exe(
    http: &Client,
    release: &ReleaseInfo,
    progress_tx: async_channel::Sender<f32>,
) -> Result<(), String> {
    let url = release
        .asset_url
        .as_deref()
        .ok_or_else(|| "В релизе нет .exe файла для Windows".to_string())?;
    if !url.starts_with("https://github.com/")
        && !url.starts_with("https://objects.githubusercontent.com/")
    {
        return Err("Небезопасный URL обновления".to_string());
    }

    let tmp_dir = std::env::temp_dir().join(format!("cosmos-update-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("Не удалось создать папку temp: {}", e))?;
    let safe_name = release
        .asset_name
        .as_deref()
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
                .collect::<String>()
        })
        .filter(|s| s.ends_with(".exe"))
        .unwrap_or_else(|| "cosmos-gpui-update.exe".to_string());
    let dest_exe: PathBuf = tmp_dir.join(safe_name);

    let resp = http
        .get(url)
        .header(
            "User-Agent",
            format!("CosmosMusicPlayer/{}", CURRENT_VERSION),
        )
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} при загрузке обновления", resp.status().as_u16()));
    }

    if let Some(cl) = resp.content_length() {
        if cl > MAX_UPDATE_BYTES {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err("Файл обновления превышает допустимый размер".to_string());
        }
    }
    let total = resp.content_length().unwrap_or(release.asset_size).max(1);
    let mut downloaded = 0u64;
    let mut file =
        std::fs::File::create(&dest_exe).map_err(|e| format!("Не удалось создать файл: {}", e))?;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let b = chunk.map_err(|e| format!("Обрыв загрузки: {}", e))?;
        downloaded = downloaded.saturating_add(b.len() as u64);
        if downloaded > MAX_UPDATE_BYTES {
            drop(file);
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err("Файл обновления превышает допустимый размер".to_string());
        }
        file.write_all(&b)
            .map_err(|e| format!("Ошибка записи: {}", e))?;
        let _ = progress_tx.try_send((downloaded as f32 / total as f32).clamp(0.0, 0.99));
    }
    file.flush().ok();
    drop(file);
    if !is_valid_pe_exe(&dest_exe) {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Err("Скачанный файл не является корректным Windows .exe".to_string());
    }
    let _ = progress_tx.try_send(1.0);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let cur_exe = std::env::current_exe()
            .map_err(|e| format!("current_exe error: {}", e))?;
        let pid = std::process::id();
        let script_path = tmp_dir.join("apply-update.ps1");
        let ps_escape = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Start-Sleep -Milliseconds 300\n\
             while (Get-Process -Id {pid} -ErrorAction SilentlyContinue) {{ Start-Sleep -Milliseconds 200 }}\n\
             Copy-Item -LiteralPath '{src}' -Destination '{dst}' -Force\n\
             Start-Process -FilePath '{dst}'\n\
             Start-Sleep -Milliseconds 400\n\
             Remove-Item -LiteralPath '{dir}' -Recurse -Force -ErrorAction SilentlyContinue\n",
            pid = pid,
            src = ps_escape(&dest_exe),
            dst = ps_escape(&cur_exe),
            dir = ps_escape(&tmp_dir),
        );
        std::fs::write(&script_path, script)
            .map_err(|e| format!("Не удалось записать скрипт: {}", e))?;
        std::process::Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script_path)
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("Не удалось запустить установщик: {}", e))?;
    }

    Ok(())
}
