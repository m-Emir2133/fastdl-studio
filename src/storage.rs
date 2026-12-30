use crate::models::{
    filename_from_url, now_ts, sanitize_filename, AppSettings, Category, DownloadItem,
    DownloadKind, DownloadStatus, Segment,
};
use crate::platform::{data_dir, is_autostart_enabled, legacy_python_dir};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn settings_file() -> PathBuf {
    data_dir().join("settings.json")
}

fn downloads_file() -> PathBuf {
    data_dir().join("downloads.json")
}

fn atomic_write_json(path: &Path, json_bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = PathBuf::from(format!("{}.tmp", path.to_string_lossy()));
    if std::fs::write(&tmp, json_bytes).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

pub fn load_settings() -> AppSettings {
    let p = settings_file();
    if p.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw) {
                if parsed.download_dir.trim().is_empty() {
                    parsed.download_dir = AppSettings::default().download_dir;
                }
                parsed.max_concurrent = parsed.max_concurrent.clamp(1, 10);
                parsed.default_connections = parsed.default_connections.clamp(1, 16);
                parsed.autostart = is_autostart_enabled();
                return parsed;
            }
        }
    }

    // First run: import relevant settings from legacy Python config if available
    let mut cfg = AppSettings::default();
    if let Some(leg) = legacy_python_dir() {
        let leg_cfg = leg.join("data").join("settings.json");
        if leg_cfg.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&leg_cfg) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(d) = v.get("download_dir").and_then(|x| x.as_str()) {
                        if !d.is_empty() && Path::new(d).exists() {
                            cfg.download_dir = d.to_string();
                        }
                    }
                    if let Some(c) = v.get("concurrent_fragments").and_then(|x| x.as_u64()) {
                        cfg.default_connections = (c as u8).clamp(1, 16);
                    }
                    if let Some(p) = v.get("proxy").and_then(|x| x.as_str()) {
                        cfg.proxy = p.to_string();
                    }
                    if let Some(cb) = v.get("cookie_browser").and_then(|x| x.as_str()) {
                        cfg.cookie_browser = cb.to_string();
                    }
                }
            }
        }
    }
    save_settings(&cfg);
    cfg
}

pub fn save_settings(settings: &AppSettings) {
    if let Ok(bytes) = serde_json::to_vec_pretty(settings) {
        atomic_write_json(&settings_file(), &bytes);
    }
}

pub fn push_recent_dir(settings: &mut AppSettings, dir: &str) {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return;
    }
    let norm_lower = trimmed.to_ascii_lowercase();
    if norm_lower == settings.download_dir.to_ascii_lowercase() {
        return;
    }
    settings
        .recent_dirs
        .retain(|d| d.to_ascii_lowercase() != norm_lower);
    settings.recent_dirs.insert(0, trimmed.to_string());
    if settings.recent_dirs.len() > 8 {
        settings.recent_dirs.truncate(8);
    }
}

pub fn load_downloads() -> Vec<DownloadItem> {
    let p = downloads_file();
    if p.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Ok(mut items) = serde_json::from_str::<Vec<DownloadItem>>(&raw) {
                for it in &mut items {
                    if matches!(it.status, DownloadStatus::Downloading | DownloadStatus::Pending) {
                        it.status = DownloadStatus::Paused;
                    }
                }
                return items;
            }
        }
    }

    // First run migration from legacy Python downloads.json or history.json
    let mut migrated = Vec::new();
    if let Some(leg) = legacy_python_dir() {
        let leg_dl = leg.join("data").join("downloads.json");
        if leg_dl.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&leg_dl) {
                migrated = import_legacy_downloads_json(&raw);
            }
        }
        if migrated.is_empty() {
            let leg_hist = leg.join("data").join("history.json");
            if leg_hist.is_file() {
                if let Ok(raw) = std::fs::read_to_string(&leg_hist) {
                    migrated = import_legacy_history_json(&raw);
                }
            }
        }
    }
    if !migrated.is_empty() {
        save_downloads(&migrated);
    }
    migrated
}

pub fn save_downloads(items: &[DownloadItem]) {
    if let Ok(bytes) = serde_json::to_vec_pretty(items) {
        atomic_write_json(&downloads_file(), &bytes);
    }
}

#[derive(Deserialize)]
struct LegacyPythonDownload {
    #[serde(default)]
    id: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    save_dir: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    in_queue: bool,
    #[serde(default)]
    total_size: i64,
    #[serde(default)]
    downloaded: u64,
    #[serde(default)]
    resumable: bool,
    #[serde(default)]
    title: String,
    #[serde(default)]
    quality: String,
    #[serde(default)]
    connections: u8,
    #[serde(default)]
    added_at: f64,
    #[serde(default)]
    finished_at: f64,
    #[serde(default)]
    segments: Vec<[u64; 3]>,
}

fn import_legacy_downloads_json(raw: &str) -> Vec<DownloadItem> {
    let Ok(rows) = serde_json::from_str::<Vec<LegacyPythonDownload>>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(rows.len());
    let mut q_idx = 1u32;
    for r in rows {
        if r.url.is_empty() {
            continue;
        }
        let status = match r.status.as_str() {
            "completed" => DownloadStatus::Completed,
            "error" => DownloadStatus::Error,
            _ if r.in_queue => DownloadStatus::Queued,
            _ => DownloadStatus::Paused,
        };
        let queue_order = if status == DownloadStatus::Queued {
            let ord = q_idx;
            q_idx += 1;
            ord
        } else {
            0
        };
        let kind = if r.kind == "media" {
            DownloadKind::Media
        } else {
            DownloadKind::Http
        };
        let cat = Category::from_str_opt(&r.category)
            .unwrap_or_else(|| Category::from_filename(&r.filename));
        let segs = r
            .segments
            .into_iter()
            .map(|s| Segment {
                start: s[0],
                end: s[1],
                downloaded: s[2],
            })
            .collect();
        out.push(DownloadItem {
            id: if r.id.is_empty() {
                Uuid::new_v4().simple().to_string()[..12].to_string()
            } else {
                r.id
            },
            url: r.url.clone(),
            final_url: String::new(),
            page_url: String::new(),
            referrer: String::new(),
            cookies: String::new(),
            user_agent: String::new(),
            kind,
            filename: if r.filename.is_empty() {
                filename_from_url(&r.url)
            } else {
                r.filename
            },
            title: r.title,
            save_dir: if r.save_dir.is_empty() {
                AppSettings::default().download_dir
            } else {
                r.save_dir
            },
            category: cat,
            quality: if r.quality.is_empty() {
                "En İyi Kalite (Oto MP4)".to_string()
            } else {
                r.quality
            },
            connections: if r.connections == 0 {
                8
            } else {
                r.connections.clamp(1, 16)
            },
            speed_limit_kbps: 0,
            status,
            queue_order,
            total_size: r.total_size,
            downloaded: r.downloaded,
            resumable: r.resumable,
            segments: segs,
            stream_url: String::new(),
            use_warp: false,
            error: String::new(),
            added_at: if r.added_at > 0.0 {
                r.added_at as i64
            } else {
                now_ts()
            },
            finished_at: r.finished_at as i64,
            speed_bps: 0.0,
            eta_secs: 0.0,
            active_connections: 0,
            status_detail: String::new(),
        });
    }
    out
}

#[derive(Deserialize)]
struct LegacyHistoryRow {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    file_path: String,
    #[serde(default)]
    format: String,
}

fn import_legacy_history_json(raw: &str) -> Vec<DownloadItem> {
    let Ok(rows) = serde_json::from_str::<Vec<LegacyHistoryRow>>(raw) else {
        return Vec::new();
    };
    let def_dir = AppSettings::default().download_dir;
    rows.into_iter()
        .filter(|h| !h.url.is_empty())
        .map(|h| {
            let fp = Path::new(&h.file_path);
            let fn_name = fp
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string)
                .unwrap_or_else(|| format!("{}.mp4", sanitize_filename(&h.title)));
            let sdir = fp
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| def_dir.clone());
            let sz = std::fs::metadata(fp).map(|m| m.len() as i64).unwrap_or(-1);
            let mut cat = Category::from_filename(&fn_name);
            if cat == Category::Other {
                cat = Category::Video;
            }
            DownloadItem {
                id: if h.id.is_empty() {
                    Uuid::new_v4().simple().to_string()[..12].to_string()
                } else {
                    h.id
                },
                url: h.url,
                final_url: String::new(),
                page_url: String::new(),
                referrer: String::new(),
                cookies: String::new(),
                user_agent: String::new(),
                kind: DownloadKind::Media,
                filename: fn_name,
                title: h.title,
                save_dir: sdir,
                category: cat,
                quality: if h.format.is_empty() {
                    "En İyi Kalite (Oto MP4)".to_string()
                } else {
                    h.format
                },
                connections: 8,
                speed_limit_kbps: 0,
                status: DownloadStatus::Completed,
                queue_order: 0,
                total_size: sz,
                downloaded: if sz > 0 { sz as u64 } else { 0 },
                resumable: true,
                segments: Vec::new(),
                stream_url: String::new(),
                use_warp: false,
                error: String::new(),
                added_at: now_ts(),
                finished_at: now_ts(),
                speed_bps: 0.0,
                eta_secs: 0.0,
                active_connections: 0,
                status_detail: String::new(),
            }
        })
        .collect()
}
