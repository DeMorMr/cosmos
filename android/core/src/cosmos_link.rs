use crate::backend::models::{Playlist, Track};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use qrcode::{Color, EcLevel, QrCode};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{Read, Write};

const MAX_INFLATED_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LINK_B64_BYTES: usize = 512 * 1024;
const MAX_TRACK_IDS: usize = 5000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactPlaylist {
    pub n: String,
    pub t: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactCosmosPayload {
    pub k: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub l: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p: Option<Vec<CompactPlaylist>>,
}

fn to_sc_id(t: &Track) -> Option<String> {
    if t.active_source.platform != crate::backend::models::Platform::SoundCloud {
        return None;
    }
    let raw = t.active_source.id.trim().trim_start_matches("sc_");
    if !raw.is_empty() && raw.len() <= 16 && raw.bytes().all(|b| b.is_ascii_digit()) {
        Some(raw.to_string())
    } else {
        None
    }
}

fn dedup_preserve(ids: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if seen.insert(id.clone()) {
            out.push(id);
        }
    }
    out
}

/// Encodes likes/playlists into a `cosmos://v1/...` (or `cosmos://j1/...`) link
/// 100% compatible with Cosmos Tauri & Android (`cosmosLink.ts`).
pub fn encode_cosmos_link(
    kind: &str,
    likes: &[Track],
    playlists: &[Playlist],
) -> (String, usize) {
    let likes_ids = dedup_preserve(likes.iter().filter_map(to_sc_id).collect());
    let pls: Vec<CompactPlaylist> = playlists
        .iter()
        .filter_map(|pl| {
            let t = dedup_preserve(pl.tracks.iter().filter_map(to_sc_id).collect());
            if t.is_empty() {
                None
            } else {
                Some(CompactPlaylist {
                    n: pl.name.clone(),
                    t,
                })
            }
        })
        .collect();

    let mut uniq = HashSet::new();
    for id in &likes_ids {
        uniq.insert(id.clone());
    }
    for pl in &pls {
        for id in &pl.t {
            uniq.insert(id.clone());
        }
    }
    let track_count = uniq.len();

    let payload = CompactCosmosPayload {
        k: kind.to_string(),
        l: if likes_ids.is_empty() {
            None
        } else {
            Some(likes_ids)
        },
        p: if pls.is_empty() { None } else { Some(pls) },
    };

    let json = serde_json::to_vec(&payload).unwrap_or_default();
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
    let compressed = if enc.write_all(&json).is_ok() {
        enc.finish().ok()
    } else {
        None
    };

    if let Some(c) = compressed {
        if c.len() < json.len() {
            return (format!("cosmos://v1/{}", URL_SAFE_NO_PAD.encode(&c)), track_count);
        }
    }
    (format!("cosmos://j1/{}", URL_SAFE_NO_PAD.encode(&json)), track_count)
}

fn sanitize_id(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches("sc_");
    if !s.is_empty() && s.len() <= 16 && s.bytes().all(|b| b.is_ascii_digit()) {
        Some(s.to_string())
    } else {
        None
    }
}

/// Decodes a `cosmos://v1/...` or `cosmos://j1/...` link with strict size & ID validation
/// to defend against zip-bomb payloads or malformed IDs.
pub fn decode_cosmos_link(raw: &str) -> Result<CompactCosmosPayload, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Вставь ссылку cosmos://".to_string());
    }

    let json_bytes: Vec<u8> = if let Some(b64) = trimmed.strip_prefix("cosmos://v1/") {
        let b64 = b64.trim();
        if b64.len() > MAX_LINK_B64_BYTES {
            return Err("Ссылка слишком большая".to_string());
        }
        let data = URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|_| "Некорректная кодировка ссылки cosmos://".to_string())?;
        let mut dec = DeflateDecoder::new(data.as_slice()).take(MAX_INFLATED_BYTES + 1);
        let mut out = Vec::new();
        dec.read_to_end(&mut out)
            .map_err(|_| "Не удалось распаковать ссылку cosmos://".to_string())?;
        if out.len() as u64 > MAX_INFLATED_BYTES {
            return Err("Ссылка слишком большая".to_string());
        }
        out
    } else if let Some(b64) = trimmed.strip_prefix("cosmos://j1/") {
        let b64 = b64.trim();
        if b64.len() > MAX_LINK_B64_BYTES {
            return Err("Ссылка слишком большая".to_string());
        }
        let data = URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|_| "Некорректная кодировка ссылки cosmos://".to_string())?;
        if data.len() as u64 > MAX_INFLATED_BYTES {
            return Err("Ссылка слишком большая".to_string());
        }
        data
    } else {
        return Err("Поддерживаются только ссылки cosmos://v1/... и cosmos://j1/...".to_string());
    };

    let mut payload: CompactCosmosPayload = serde_json::from_slice(&json_bytes)
        .map_err(|_| "Некорректные данные внутри ссылки".to_string())?;

    let mut budget = MAX_TRACK_IDS;
    if let Some(ls) = payload.l.take() {
        let cleaned: Vec<String> = dedup_preserve(ls.iter().filter_map(|s| sanitize_id(s)).collect())
            .into_iter()
            .take(budget)
            .collect();
        budget = budget.saturating_sub(cleaned.len());
        payload.l = if cleaned.is_empty() { None } else { Some(cleaned) };
    }
    if let Some(pls) = payload.p.take() {
        let mut cleaned_pls = Vec::new();
        for pl in pls {
            let name = pl
                .n
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect::<String>()
                .trim()
                .to_string();
            if name.is_empty() || budget == 0 {
                continue;
            }
            let ts: Vec<String> = dedup_preserve(pl.t.iter().filter_map(|s| sanitize_id(s)).collect())
                .into_iter()
                .take(budget)
                .collect();
            budget = budget.saturating_sub(ts.len());
            if !ts.is_empty() {
                cleaned_pls.push(CompactPlaylist { n: name, t: ts });
            }
        }
        payload.p = if cleaned_pls.is_empty() {
            None
        } else {
            Some(cleaned_pls)
        };
    }

    Ok(payload)
}

pub fn collect_payload_ids(payload: &CompactCosmosPayload) -> Vec<String> {
    let mut ids = Vec::new();
    if let Some(ref l) = payload.l {
        ids.extend(l.iter().cloned());
    }
    if let Some(ref pls) = payload.p {
        for pl in pls {
            ids.extend(pl.t.iter().cloned());
        }
    }
    dedup_preserve(ids)
}

/// Generates a QR matrix (`(side_modules, row_major_dark_bits)`) at EC level L
/// for maximum density on direct `cosmos://` links. Returns `None` if payload exceeds QR v40.
pub fn build_qr_matrix(data: &str) -> Option<(usize, Vec<bool>)> {
    let qr = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::L).ok()?;
    let w = qr.width();
    let mut bits = Vec::with_capacity(w * w);
    for y in 0..w {
        for x in 0..w {
            bits.push(qr[(x, y)] == Color::Dark);
        }
    }
    Some((w, bits))
}
