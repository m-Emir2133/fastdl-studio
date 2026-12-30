use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use url::Url;
use uuid::Uuid;

pub const APP_VERSION: &str = "3.1.1";
pub const RELEASE_DATE: &str = "2026-12-30";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: String,
    pub title: String,
    pub highlights: Vec<String>,
}

pub fn get_changelog() -> Vec<ChangelogEntry> {
    vec![
        ChangelogEntry {
            version: "3.1.1".to_string(),
            date: "2026-12-30".to_string(),
            title: "Chrome Eklentisi Onarımı".to_string(),
            highlights: vec![
                "YouTube, X ve diğer sitelerdeki indirme düğmeleri güncel Chrome'da yeniden çalışıyor".to_string(),
                "Tanınmayan sitelerde web sayfası yerine videonun kendisi indiriliyor".to_string(),
                "Uygulama kapalıyken verilen indirme, uygulama açılınca otomatik ekleniyor".to_string(),
                "Web sitelerinin yerel uygulama API'sine erişimi engellendi".to_string(),
            ],
        },
        ChangelogEntry {
            version: "3.1.0".to_string(),
            date: "2026-11-24".to_string(),
            title: "Antigravity Monokrom Tasarım & Cloudflare WARP Gizlilik Tüneli".to_string(),
            highlights: vec![
                "Antigravity modern siyah/platin monokrom koyu tema ve vektörel ikon seti".to_string(),
                "Mat siyah squircle masaüstü uygulama ikonu".to_string(),
                "Cloudflare WARP (SOCKS5h & WARP+DoH) entegrasyonu ile DNS ve IP gizleyerek indirme".to_string(),
                "Uygulama içi gizli tünel (diğer PC uygulamalarını etkilemez) ve canlı gizlilik testi".to_string(),
            ],
        },
        ChangelogEntry {
            version: "3.0.0".to_string(),
            date: "2026-11-24".to_string(),
            title: "FastDL Studio — Yerel Rust Motoru ve Gelişmiş Sıra Stüdyosu".to_string(),
            highlights: vec![
                "Tamamen yerel Rust (Tokio + Axum + Reqwest + WebView2) masaüstü mimarisine geçiş".to_string(),
                "16 bağlantıya kadar dinamik parça bölmeli (work-stealing) süper hızlı HTTP motoru".to_string(),
                "Gelişmiş İndirme Sırası (Kuyruk): ↑ / ↓ / ⏫ öncelik sıralama, toplu link ekleme ve zamanlayıcı".to_string(),
                "Esnek kayıt konumu: Yerel Windows klasör seçici, tek tık hızlı klasör çipleri ve kategori alt klasörleri".to_string(),
                "Dosya bazlı indirme seçenekleri: Kalite (4K/1080p/MP3), parça sayısı, hız sınırı, Referer/Cookie".to_string(),
                "Chrome eklentisi v2.0 (127.0.0.1:48123) ve fastdl:// protokolü ile tam uyumluluk".to_string(),
            ],
        },
        ChangelogEntry {
            version: "2.0.0".to_string(),
            date: "2026-10-18".to_string(),
            title: "IDM Tarzı İndirme Yöneticisi ve Chrome Yakalama".to_string(),
            highlights: vec![
                "Chrome eklentisinden otomatik indirme yakalama ve evrensel video paneli".to_string(),
                "Çok parçalı HTTP indirme ve canlı segment haritası".to_string(),
                "Zamanlayıcı ve eşzamanlı indirme kuyruğu".to_string(),
            ],
        },
        ChangelogEntry {
            version: "1.0.0".to_string(),
            date: "2026-09-13".to_string(),
            title: "İlk Sürüm — Evrensel Video İndirici".to_string(),
            highlights: vec![
                "yt-dlp ve FFmpeg tabanlı YouTube, Twitter/X ve web video indirme".to_string(),
                "Otomatik anti-bot çözümü ve Chrome eklenti köprüsü".to_string(),
            ],
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Pending,
    Downloading,
    Paused,
    Completed,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadKind {
    Http,
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    #[serde(rename = "Video")]
    Video,
    #[serde(rename = "Müzik")]
    Music,
    #[serde(rename = "Program")]
    Program,
    #[serde(rename = "Arşiv")]
    Archive,
    #[serde(rename = "Belge")]
    Document,
    #[serde(rename = "Diğer")]
    Other,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Video => "Video",
            Category::Music => "Müzik",
            Category::Program => "Program",
            Category::Archive => "Arşiv",
            Category::Document => "Belge",
            Category::Other => "Diğer",
        }
    }

    pub fn subfolder_name(self) -> &'static str {
        match self {
            Category::Video => "Videolar",
            Category::Music => "Müzikler",
            Category::Program => "Programlar",
            Category::Archive => "Arşivler",
            Category::Document => "Belgeler",
            Category::Other => "Diğer",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim() {
            "Video" => Some(Category::Video),
            "Müzik" | "Music" => Some(Category::Music),
            "Program" => Some(Category::Program),
            "Arşiv" | "Archive" => Some(Category::Archive),
            "Belge" | "Document" => Some(Category::Document),
            "Diğer" | "Other" => Some(Category::Other),
            _ => None,
        }
    }

    pub fn from_filename(filename: &str) -> Self {
        let ext = Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "m4v" | "wmv" | "ts" | "3gp"
            | "mpg" | "mpeg" | "m3u8" | "mpd" => Category::Video,
            "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "opus" | "wma" | "alac" => {
                Category::Music
            }
            "exe" | "msi" | "apk" | "dmg" | "deb" | "rpm" | "appx" | "msix" | "bat" | "jar"
            | "xapk" => Category::Program,
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "tgz" | "cab" | "img"
            | "bin" => Category::Archive,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "epub" | "csv"
            | "odt" | "ods" | "rtf" | "mobi" => Category::Document,
            _ => Category::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub final_url: String,
    #[serde(default)]
    pub page_url: String,
    #[serde(default)]
    pub referrer: String,
    #[serde(default)]
    pub cookies: String,
    #[serde(default)]
    pub user_agent: String,
    pub kind: DownloadKind,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub title: String,
    pub save_dir: String,
    pub category: Category,
    #[serde(default = "default_quality")]
    pub quality: String,
    #[serde(default = "default_connections")]
    pub connections: u8,
    #[serde(default)]
    pub speed_limit_kbps: u64,
    pub status: DownloadStatus,
    #[serde(default)]
    pub queue_order: u32,
    #[serde(default = "default_neg_one")]
    pub total_size: i64,
    #[serde(default)]
    pub downloaded: u64,
    #[serde(default)]
    pub resumable: bool,
    #[serde(default)]
    pub segments: Vec<Segment>,
    #[serde(default)]
    pub stream_url: String,
    #[serde(default)]
    pub use_warp: bool,
    #[serde(default)]
    pub error: String,
    pub added_at: i64,
    #[serde(default)]
    pub finished_at: i64,

    // Runtime-only telemetry (persisted values reset on load)
    #[serde(skip_deserializing, default)]
    pub speed_bps: f64,
    #[serde(skip_deserializing, default)]
    pub eta_secs: f64,
    #[serde(skip_deserializing, default)]
    pub active_connections: u8,
    #[serde(skip_deserializing, default)]
    pub status_detail: String,
}

fn default_quality() -> String {
    "En İyi Kalite (Oto MP4)".to_string()
}

fn default_connections() -> u8 {
    8
}

fn default_neg_one() -> i64 {
    -1
}

impl DownloadItem {
    pub fn file_path(&self) -> Option<std::path::PathBuf> {
        if self.filename.is_empty() {
            None
        } else {
            Some(Path::new(&self.save_dir).join(&self.filename))
        }
    }

    pub fn part_path(&self) -> Option<std::path::PathBuf> {
        self.file_path()
            .map(|p| std::path::PathBuf::from(format!("{}.fvdpart", p.to_string_lossy())))
    }

    pub fn progress_ratio(&self) -> f64 {
        if self.status == DownloadStatus::Completed {
            return 1.0;
        }
        if self.total_size > 0 {
            (self.downloaded as f64 / self.total_size as f64).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn display_name(&self) -> String {
        if !self.filename.is_empty() {
            self.filename.clone()
        } else if !self.title.is_empty() {
            self.title.clone()
        } else {
            let from_url = filename_from_url(&self.url);
            if !from_url.is_empty() {
                from_url
            } else {
                self.url.clone()
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub download_dir: String,
    pub recent_dirs: Vec<String>,
    pub category_subfolders: bool,
    pub max_concurrent: usize,
    pub default_connections: u8,
    pub default_quality: String,
    pub global_speed_limit_kbps: u64,
    pub show_capture_dialog: bool,
    pub schedule_enabled: bool,
    pub schedule_start: String,
    pub schedule_stop: String,
    pub autostart: bool,
    pub proxy: String,
    pub use_aria2: bool,
    pub cookie_browser: String,
    pub notifications: bool,
    pub theme: String,
    pub warp_enabled: bool,
    pub warp_mode: String, // "proxy" (app-only socks5h + remote DNS) | "warp_doh" (full system)
    pub warp_proxy_port: u16,
}

impl Default for AppSettings {
    fn default() -> Self {
        let dl_dir = dirs::download_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .to_string_lossy()
            .to_string();
        Self {
            download_dir: dl_dir,
            recent_dirs: Vec::new(),
            category_subfolders: false,
            max_concurrent: 3,
            default_connections: 8,
            default_quality: "En İyi Kalite (Oto MP4)".to_string(),
            global_speed_limit_kbps: 0,
            show_capture_dialog: true,
            schedule_enabled: false,
            schedule_start: "02:00".to_string(),
            schedule_stop: "".to_string(),
            autostart: false,
            proxy: "".to_string(),
            use_aria2: false,
            cookie_browser: "Kapalı".to_string(),
            notifications: true,
            theme: "dark".to_string(),
            warp_enabled: false,
            warp_mode: "warp_doh".to_string(),
            warp_proxy_port: 40000,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddDownloadRequest {
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub save_dir: String,
    #[serde(default)]
    pub use_category_subfolder: Option<bool>,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub connections: Option<u8>,
    #[serde(default)]
    pub speed_limit_kbps: Option<u64>,
    #[serde(default = "default_start_mode")]
    pub start_mode: String, // "now" | "queue_bottom" | "queue_top" | "paused"
    #[serde(default)]
    pub referrer: String,
    #[serde(default)]
    pub page_url: String,
    #[serde(default)]
    pub cookies: String,
    #[serde(default)]
    pub user_agent: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub stream_url: String,
    #[serde(default = "default_neg_one")]
    pub file_size: i64,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub use_warp: Option<bool>,
}

fn default_start_mode() -> String {
    "now".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapturePrompt {
    pub id: String,
    pub url: String,
    pub page_url: String,
    pub referrer: String,
    pub filename: String,
    pub mime: String,
    pub file_size: i64,
    pub cookies: String,
    pub user_agent: String,
    pub title: String,
    pub stream_url: String,
    pub quality: String,
    pub source: String,
    pub category: Category,
    pub kind: DownloadKind,
    pub suggested_save_dir: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeResponse {
    pub ok: bool,
    pub url: String,
    pub final_url: String,
    pub kind: DownloadKind,
    pub filename: String,
    pub title: String,
    pub category: Category,
    pub total_size: i64,
    pub resumable: bool,
    pub duration_secs: Option<u64>,
    pub uploader: String,
    pub formats: Vec<String>,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FolderPreset {
    pub label: String,
    pub path: String,
    pub kind: String, // "system" | "default" | "recent"
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineDiagnostics {
    pub app_version: String,
    pub release_date: String,
    pub engine_mode: String,
    pub ytdlp_path: String,
    pub ytdlp_available: bool,
    pub ffmpeg_path: String,
    pub ffmpeg_available: bool,
    pub aria2_path: String,
    pub aria2_available: bool,
    pub node_path: String,
    pub node_available: bool,
    pub changelog: Vec<ChangelogEntry>,
}

// ---------------------------------------------------------------------------
// Filename / URL utilities
// ---------------------------------------------------------------------------

pub const VIDEO_SITE_DOMAINS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "twitter.com",
    "x.com",
    "t.co",
    "tiktok.com",
    "instagram.com",
    "facebook.com",
    "fb.watch",
    "pornhub.com",
    "pornhubpremium.com",
    "redtube.com",
    "youporn.com",
    "xhamster.com",
    "xnxx.com",
    "xvideos.com",
    "vimeo.com",
    "dailymotion.com",
    "twitch.tv",
    "reddit.com",
    "redd.it",
    "soundcloud.com",
    "bilibili.com",
    "ok.ru",
    "vk.com",
];

pub const DIRECT_FILE_EXTS: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso", "tgz", "cab", "img", "bin", "exe", "msi",
    "apk", "dmg", "deb", "rpm", "appx", "msix", "pdf", "doc", "docx", "xls", "xlsx", "ppt",
    "pptx", "txt", "epub", "csv", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "mp4",
    "mkv", "webm", "avi", "mov", "flv", "m4v", "wmv", "torrent",
];

pub fn sanitize_filename(name: &str) -> String {
    let replaced: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\n' | '\r' | '\t' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    let trimmed = replaced.trim_matches(|c| c == ' ' || c == '.');
    let safe = if trimmed.is_empty() {
        "indirme".to_string()
    } else {
        trimmed.to_string()
    };
    if safe.chars().count() > 170 {
        if let Some((base, ext)) = safe.rsplit_once('.') {
            if ext.len() <= 10 {
                let keep = 170usize.saturating_sub(ext.len() + 1);
                let b: String = base.chars().take(keep).collect();
                return format!("{}.{}", b, ext);
            }
        }
        safe.chars().take(170).collect()
    } else {
        safe
    }
}

pub fn filename_from_url(raw_url: &str) -> String {
    let Ok(parsed) = Url::parse(raw_url) else {
        return String::new();
    };
    let Some(mut segs) = parsed.path_segments() else {
        return String::new();
    };
    let last = segs.next_back().unwrap_or("");
    if last.is_empty() {
        return String::new();
    }
    let decoded = urlencoding::decode(last)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| last.to_string());
    let cleaned = sanitize_filename(&decoded);
    if cleaned == "indirme" {
        String::new()
    } else {
        cleaned
    }
}

pub fn detect_download_kind(url: &str, source: &str, mime: &str, filename: &str) -> DownloadKind {
    let low = url.to_ascii_lowercase();
    if low.contains(".m3u8")
        || low.contains(".mpd")
        || low.contains("mpegurl")
        || low.contains("dash+xml")
    {
        return DownloadKind::Media;
    }
    if source == "capture" {
        return DownloadKind::Http;
    }
    if let Ok(parsed) = Url::parse(url) {
        let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
        let path_ext = Path::new(parsed.path())
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let fn_ext = Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let is_video_host = VIDEO_SITE_DOMAINS.iter().any(|d| host.contains(d));
        if is_video_host && !DIRECT_FILE_EXTS.contains(&path_ext.as_str()) {
            return DownloadKind::Media;
        }
        if DIRECT_FILE_EXTS.contains(&fn_ext.as_str())
            || DIRECT_FILE_EXTS.contains(&path_ext.as_str())
        {
            return DownloadKind::Http;
        }
        if !mime.is_empty()
            && !mime.to_ascii_lowercase().contains("text/html")
            && !mime.to_ascii_lowercase().contains("mpegurl")
        {
            return DownloadKind::Http;
        }
        if is_video_host {
            return DownloadKind::Media;
        }
    }
    DownloadKind::Http
}

pub fn unique_path(path: &Path) -> std::path::PathBuf {
    let part = std::path::PathBuf::from(format!("{}.fvdpart", path.to_string_lossy()));
    if !path.exists() && !part.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("indirme");
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    for i in 1..10_000u32 {
        let candidate_name = if ext.is_empty() {
            format!("{} ({})", stem, i)
        } else {
            format!("{} ({}).{}", stem, i, ext)
        };
        let cand = parent.join(candidate_name);
        let cand_part = std::path::PathBuf::from(format!("{}.fvdpart", cand.to_string_lossy()));
        if !cand.exists() && !cand_part.exists() {
            return cand;
        }
    }
    parent.join(format!(
        "{}_{}",
        stem,
        &Uuid::new_v4().simple().to_string()[..6]
    ))
}

pub fn now_ts() -> i64 {
    Utc::now().timestamp()
}
