use crate::manager::{DownloadManager, UpdateItemOptions};
use crate::models::{
    detect_download_kind, filename_from_url, get_changelog, now_ts, sanitize_filename,
    AddDownloadRequest, AppSettings, CapturePrompt, Category, DownloadKind, DownloadStatus,
    EngineDiagnostics, APP_VERSION, RELEASE_DATE,
};
use crate::platform::{
    current_desktop_name, find_aria2, find_ffmpeg, find_node, find_ytdlp, get_folder_presets,
    legacy_python_dir, new_hidden_tokio_command, open_path_shell, pick_folder_dialog,
    reveal_in_explorer,
};
use axum::extract::{Path as AxumPath, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use uuid::Uuid;

pub const DEFAULT_PORT: u16 = 48123;

const UI_HTML: &str = include_str!("../ui/index.html");
const UI_CSS: &str = include_str!("../ui/styles.css");
const UI_JS: &str = include_str!("../ui/app.js");
const APP_LOGO: &[u8] = include_bytes!("../assets/app_icon.png");

#[derive(Clone)]
pub struct AppState {
    pub manager: Arc<DownloadManager>,
    pub on_stop_app: Arc<dyn Fn() + Send + Sync>,
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        // Desktop Studio UI
        .route("/", get(serve_index))
        .route("/assets/styles.css", get(serve_css))
        .route("/assets/app.js", get(serve_js))
        .route("/assets/logo.png", get(serve_logo))
        // Chrome Extension v2.0 Bridge + Legacy Compatibility
        .route("/api/status", get(api_status))
        .route("/api/status/", get(api_status))
        .route("/api/add", post(api_extension_add))
        .route("/api/add/", post(api_extension_add))
        .route("/api/download", post(api_extension_add))
        .route("/api/download/", post(api_extension_add))
        .route("/api/open", post(api_open_window))
        .route("/api/open/", post(api_open_window))
        .route("/api/folder", post(api_open_default_folder))
        .route("/api/folder/", post(api_open_default_folder))
        .route("/api/stop", post(api_stop_app))
        .route("/api/stop/", post(api_stop_app))
        // Desktop Studio API
        .route("/api/state", get(api_state))
        .route("/api/probe", post(api_probe))
        .route("/api/items/add", post(api_items_add))
        .route("/api/items/:id/action", post(api_item_action))
        .route("/api/items/:id/open", post(api_item_open))
        .route("/api/items/:id/reveal", post(api_item_reveal))
        .route("/api/items/:id", delete(api_item_delete))
        .route("/api/queue/action", post(api_queue_action))
        .route("/api/queue/reorder", post(api_queue_reorder))
        .route("/api/captures/:id/resolve", post(api_resolve_capture))
        .route("/api/dialog/pick-folder", post(api_pick_folder))
        .route("/api/folders/presets", get(api_folder_presets))
        .route("/api/settings", get(api_get_settings).post(api_post_settings))
        .route("/api/version", get(api_version))
        .route("/api/engine/update-ytdlp", post(api_update_ytdlp))
        .route("/api/warp/status", get(api_warp_status))
        .route("/api/warp/toggle", post(api_warp_toggle))
        .route("/api/warp/verify", post(api_warp_verify))
        .layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::predicate(|origin, _| is_trusted_origin(origin)))
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .layer(middleware::from_fn(reject_foreign_origin))
        .with_state(state)
}

/// Yalnızca tarayıcı eklentisi ve uygulamanın kendi arayüzü API'yi kullanabilir.
fn is_trusted_origin(origin: &HeaderValue) -> bool {
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    if origin.starts_with("chrome-extension://") || origin.starts_with("moz-extension://") {
        return true;
    }
    url::Url::parse(origin)
        .ok()
        .and_then(|u| u.host_str().map(|h| h == "127.0.0.1" || h == "localhost"))
        .unwrap_or(false)
}

/// Rastgele bir web sitesinin indirme eklemesini, geçmişi okumasını veya uygulamayı kapatmasını engeller.
async fn reject_foreign_origin(req: Request, next: Next) -> Response {
    match req.headers().get(header::ORIGIN) {
        Some(origin) if !is_trusted_origin(origin) => StatusCode::FORBIDDEN.into_response(),
        _ => next.run(req).await,
    }
}

async fn serve_index() -> Html<&'static str> {
    Html(UI_HTML)
}

async fn serve_css() -> Response {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        UI_CSS,
    )
        .into_response()
}

async fn serve_js() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        UI_JS,
    )
        .into_response()
}

async fn serve_logo() -> Response {
    ([(header::CONTENT_TYPE, "image/png")], APP_LOGO).into_response()
}

// ------------------------------------------------------------------ Extension
async fn api_status(State(st): State<AppState>) -> Json<serde_json::Value> {
    let mut base = serde_json::json!({
        "status": "online",
        "app": "FastDL Studio",
        "mode": "IDM-Rust",
        "version": APP_VERSION,
        "desktop": current_desktop_name(),
    });
    let extra = st.manager.get_extension_status();
    if let (Some(b_obj), Some(e_obj)) = (base.as_object_mut(), extra.as_object()) {
        for (k, v) in e_obj {
            b_obj.insert(k.clone(), v.clone());
        }
    }
    Json(base)
}

#[derive(Deserialize)]
struct MediaCandidate {
    #[serde(default)]
    url: String,
    #[serde(default, rename = "type")]
    kind_type: String,
    #[serde(default)]
    size: i64,
}

#[derive(Deserialize)]
struct ExtensionAddBody {
    #[serde(default)]
    url: String,
    #[serde(default)]
    stream_url: String,
    #[serde(default)]
    video_src: String,
    #[serde(default)]
    media_candidates: Vec<MediaCandidate>,
    #[serde(default)]
    page_url: String,
    #[serde(default)]
    referrer: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    mime: String,
    #[serde(default = "def_neg")]
    file_size: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    cookies: String,
    #[serde(default)]
    user_agent: String,
    #[serde(default)]
    quality: String,
    #[serde(default)]
    source: String,
    #[serde(default = "def_true")]
    auto_start: bool,
    #[serde(default)]
    open_window: bool,
}

fn def_neg() -> i64 {
    -1
}
fn def_true() -> bool {
    true
}

async fn api_extension_add(
    State(st): State<AppState>,
    Json(body): Json<ExtensionAddBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    let mut url = body.url.trim().to_string();
    let mut stream_url = body.stream_url.trim().to_string();

    if stream_url.is_empty() && !body.media_candidates.is_empty() {
        if let Some(hls) = body
            .media_candidates
            .iter()
            .rev()
            .find(|c| !c.url.is_empty() && (c.kind_type == "hls" || c.kind_type == "dash"))
        {
            stream_url = hls.url.clone();
        } else if let Some(best) = body
            .media_candidates
            .iter()
            .filter(|c| !c.url.is_empty())
            .max_by_key(|c| c.size)
        {
            stream_url = best.url.clone();
        }
    }
    if stream_url.is_empty()
        && (body.video_src.starts_with("http://") || body.video_src.starts_with("https://"))
    {
        stream_url = body.video_src.trim().to_string();
    }
    if url.is_empty() && !stream_url.is_empty() {
        url = stream_url.clone();
    }
    if url.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "URL boş olamaz" })),
        );
    }

    let quality = if body.quality.trim().is_empty() {
        "En İyi Kalite (Oto MP4)".to_string()
    } else {
        body.quality.trim().to_string()
    };
    let source = if body.source.trim().is_empty() {
        "extension".to_string()
    } else {
        body.source.trim().to_string()
    };
    // Video paneli sayfa adresini gönderir; tanınmayan sitelerde de dosya değil video olarak işlenmeli
    let kind = if source == "video_panel" {
        DownloadKind::Media
    } else {
        detect_download_kind(&url, &source, &body.mime, &body.filename)
    };

    let clean_fn = if !body.filename.trim().is_empty() {
        sanitize_filename(&body.filename)
    } else if kind == DownloadKind::Http {
        filename_from_url(&url)
    } else if !body.title.trim().is_empty() {
        format!("{}.mp4", sanitize_filename(&body.title))
    } else {
        String::new()
    };
    let mut cat = Category::from_filename(&clean_fn);
    if cat == Category::Other && kind == DownloadKind::Media {
        cat = if quality.contains("MP3") || quality.contains("M4A") {
            Category::Music
        } else {
            Category::Video
        };
    }

    let settings = st.manager.get_settings();
    let prompt = CapturePrompt {
        id: Uuid::new_v4().simple().to_string()[..12].to_string(),
        url: url.clone(),
        page_url: body.page_url.trim().to_string(),
        referrer: body.referrer.trim().to_string(),
        filename: clean_fn,
        mime: body.mime.trim().to_string(),
        file_size: body.file_size,
        cookies: body.cookies,
        user_agent: body.user_agent,
        title: body.title.trim().to_string(),
        stream_url,
        quality: quality.clone(),
        source,
        category: cat,
        kind,
        suggested_save_dir: settings.download_dir,
        created_at: now_ts(),
    };

    let item_id = st.manager.push_capture_or_add(prompt, body.auto_start);
    if body.open_window {
        st.manager.restore_window();
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "success": true,
            "id": item_id,
            "message": "İndirme Yöneticisine eklendi.",
            "url": url,
            "quality": quality
        })),
    )
}

async fn api_open_window(State(st): State<AppState>) -> Json<serde_json::Value> {
    st.manager.restore_window();
    Json(serde_json::json!({ "success": true }))
}

async fn api_open_default_folder(State(st): State<AppState>) -> Json<serde_json::Value> {
    let dir = st.manager.get_settings().download_dir;
    let _ = open_path_shell(&dir);
    Json(serde_json::json!({ "success": true }))
}

async fn api_stop_app(State(st): State<AppState>) -> Json<serde_json::Value> {
    let stop_fn = st.on_stop_app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        stop_fn();
    });
    Json(serde_json::json!({ "success": true, "message": "Motor kapatılıyor..." }))
}

// ----------------------------------------------------------------- Studio UI
async fn api_state(State(st): State<AppState>) -> Json<serde_json::Value> {
    let items = st.manager.snapshot_items();
    let settings = st.manager.get_settings();
    let captures = st.manager.get_pending_captures();
    let queue_running = st.manager.queue_running.load(Ordering::Relaxed);
    let total_speed_bps: f64 = items
        .iter()
        .filter(|i| i.status == DownloadStatus::Downloading)
        .map(|i| i.speed_bps)
        .sum();
    let active_count = items
        .iter()
        .filter(|i| i.status == DownloadStatus::Downloading)
        .count();
    let queued_count = items
        .iter()
        .filter(|i| i.status == DownloadStatus::Queued)
        .count();

    let warp = st.manager.get_cached_warp();

    Json(serde_json::json!({
        "version": APP_VERSION,
        "items": items,
        "queue_running": queue_running,
        "settings": settings,
        "pending_captures": captures,
        "total_speed_bps": total_speed_bps,
        "active_count": active_count,
        "queued_count": queued_count,
        "warp": warp,
    }))
}

#[derive(Deserialize)]
struct ProbeReq {
    url: String,
    #[serde(default)]
    referrer: String,
    #[serde(default)]
    cookies: String,
    #[serde(default)]
    user_agent: String,
}

async fn api_probe(
    State(st): State<AppState>,
    Json(req): Json<ProbeReq>,
) -> Json<serde_json::Value> {
    let res = st
        .manager
        .probe(&req.url, &req.referrer, &req.cookies, &req.user_agent)
        .await;
    Json(serde_json::to_value(res).unwrap_or_default())
}

async fn api_items_add(
    State(st): State<AppState>,
    Json(req): Json<AddDownloadRequest>,
) -> Json<serde_json::Value> {
    let added = st.manager.add_downloads(req);
    Json(serde_json::json!({
        "success": !added.is_empty(),
        "count": added.len(),
        "items": added
    }))
}

#[derive(Deserialize)]
struct ItemActionReq {
    action: String,
    #[serde(default)]
    save_dir: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    quality: Option<String>,
    #[serde(default)]
    connections: Option<u8>,
    #[serde(default)]
    speed_limit_kbps: Option<u64>,
}

async fn api_item_action(
    State(st): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<ItemActionReq>,
) -> Json<serde_json::Value> {
    let opts = if req.action == "update_options" {
        Some(UpdateItemOptions {
            save_dir: req.save_dir,
            filename: req.filename,
            quality: req.quality,
            connections: req.connections,
            speed_limit_kbps: req.speed_limit_kbps,
        })
    } else {
        None
    };

    match st.manager.item_action(&id, &req.action, opts) {
        Ok(()) => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e })),
    }
}

async fn api_item_open(
    State(st): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Json<serde_json::Value> {
    let items = st.manager.snapshot_items();
    let Some(it) = items.into_iter().find(|x| x.id == id) else {
        return Json(serde_json::json!({ "success": false, "error": "Bulunamadı" }));
    };
    let res = if let Some(fp) = it.file_path() {
        if fp.is_file() {
            open_path_shell(&fp.to_string_lossy())
        } else {
            open_path_shell(&it.save_dir)
        }
    } else {
        open_path_shell(&it.save_dir)
    };
    match res {
        Ok(()) => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e })),
    }
}

async fn api_item_reveal(
    State(st): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Json<serde_json::Value> {
    let items = st.manager.snapshot_items();
    let Some(it) = items.into_iter().find(|x| x.id == id) else {
        return Json(serde_json::json!({ "success": false, "error": "Bulunamadı" }));
    };
    let fp = it
        .file_path()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    match reveal_in_explorer(&fp, &it.save_dir) {
        Ok(()) => Json(serde_json::json!({ "success": true })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e })),
    }
}

#[derive(Deserialize)]
struct DeleteQuery {
    #[serde(default)]
    delete_file: bool,
}

async fn api_item_delete(
    State(st): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<DeleteQuery>,
) -> Json<serde_json::Value> {
    st.manager.delete_item(&id, q.delete_file);
    Json(serde_json::json!({ "success": true }))
}

#[derive(Deserialize)]
struct QueueActionReq {
    action: String,
}

async fn api_queue_action(
    State(st): State<AppState>,
    Json(req): Json<QueueActionReq>,
) -> Json<serde_json::Value> {
    match req.action.as_str() {
        "start" => st.manager.start_queue(),
        "stop" => st.manager.stop_queue(),
        "pause_all" => st.manager.pause_all(),
        "resume_all" => st.manager.resume_all_paused(),
        "clear_completed" => st.manager.clear_completed(),
        _ => {}
    }
    Json(serde_json::json!({ "success": true }))
}

#[derive(Deserialize)]
struct ReorderQueueReq {
    ordered_ids: Vec<String>,
}

async fn api_queue_reorder(
    State(st): State<AppState>,
    Json(req): Json<ReorderQueueReq>,
) -> Json<serde_json::Value> {
    st.manager.reorder_queue(req.ordered_ids);
    Json(serde_json::json!({ "success": true }))
}

#[derive(Deserialize)]
struct ResolveCaptureReq {
    accept: bool,
    #[serde(default)]
    request: Option<AddDownloadRequest>,
}

async fn api_resolve_capture(
    State(st): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<ResolveCaptureReq>,
) -> Json<serde_json::Value> {
    let accept_req = if req.accept { req.request } else { None };
    let added = st.manager.resolve_capture(&id, accept_req);
    Json(serde_json::json!({ "success": true, "added": added.len() }))
}

#[derive(Deserialize)]
struct PickFolderReq {
    #[serde(default)]
    initial: Option<String>,
}

async fn api_pick_folder(
    State(st): State<AppState>,
    req_opt: Option<Json<PickFolderReq>>,
) -> Json<serde_json::Value> {
    let initial = req_opt
        .and_then(|j| j.0.initial)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| st.manager.get_settings().download_dir);

    let chosen = tokio::task::spawn_blocking(move || pick_folder_dialog(Some(&initial)))
        .await
        .ok()
        .flatten();

    match chosen {
        Some(path) => Json(serde_json::json!({ "cancelled": false, "path": path })),
        None => Json(serde_json::json!({ "cancelled": true, "path": "" })),
    }
}

async fn api_folder_presets(State(st): State<AppState>) -> Json<serde_json::Value> {
    let settings = st.manager.get_settings();
    let presets = get_folder_presets(&settings);
    Json(serde_json::json!({ "presets": presets, "default_dir": settings.download_dir }))
}

async fn api_get_settings(State(st): State<AppState>) -> Json<AppSettings> {
    Json(st.manager.get_settings())
}

async fn api_post_settings(
    State(st): State<AppState>,
    Json(next): Json<AppSettings>,
) -> Json<serde_json::Value> {
    let saved = st.manager.update_settings(next);
    Json(serde_json::json!({ "success": true, "settings": saved }))
}

async fn api_version() -> Json<EngineDiagnostics> {
    let yt = find_ytdlp();
    let ff = find_ffmpeg();
    let a2 = find_aria2();
    let nd = find_node();
    Json(EngineDiagnostics {
        app_version: APP_VERSION.to_string(),
        release_date: RELEASE_DATE.to_string(),
        engine_mode: "Native Rust (Tokio + Reqwest + WebView2)".to_string(),
        ytdlp_available: yt.is_some(),
        ytdlp_path: yt.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        ffmpeg_available: ff.is_some(),
        ffmpeg_path: ff.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        aria2_available: a2.is_some(),
        aria2_path: a2.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        node_available: nd.is_some(),
        node_path: nd.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        changelog: get_changelog(),
    })
}

async fn api_update_ytdlp() -> Json<serde_json::Value> {
    // Prefer pip upgrade in legacy venv if present, else `yt-dlp -U`
    if let Some(leg) = legacy_python_dir() {
        let pip = leg.join(".venv").join("Scripts").join("pip.exe");
        if pip.is_file() {
            if let Ok(out) = new_hidden_tokio_command(pip)
                .args(["install", "--upgrade", "yt-dlp"])
                .output()
                .await
            {
                if out.status.success() {
                    return Json(serde_json::json!({
                        "success": true,
                        "message": "yt-dlp başarıyla güncellendi!"
                    }));
                }
            }
        }
    }
    if let Some(yt) = find_ytdlp() {
        if let Ok(out) = new_hidden_tokio_command(yt).arg("-U").output().await {
            if out.status.success() {
                return Json(serde_json::json!({
                    "success": true,
                    "message": "yt-dlp başarıyla güncellendi!"
                }));
            }
        }
    }
    Json(serde_json::json!({
        "success": false,
        "message": "yt-dlp güncellenemedi."
    }))
}

async fn api_warp_status(State(st): State<AppState>) -> Json<serde_json::Value> {
    let ws = st.manager.refresh_warp_status().await;
    Json(serde_json::to_value(ws).unwrap_or_default())
}

#[derive(Deserialize)]
struct WarpToggleReq {
    enable: bool,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    proxy_port: Option<u16>,
}

async fn api_warp_toggle(
    State(st): State<AppState>,
    Json(req): Json<WarpToggleReq>,
) -> Json<serde_json::Value> {
    match st
        .manager
        .set_warp_state(req.enable, req.mode, req.proxy_port)
        .await
    {
        Ok(ws) => Json(serde_json::json!({ "success": true, "warp": ws })),
        Err(e) => Json(serde_json::json!({ "success": false, "error": e })),
    }
}

async fn api_warp_verify(State(st): State<AppState>) -> Json<serde_json::Value> {
    let ws = st.manager.refresh_warp_status().await;
    let s = st.manager.get_settings();
    let proxy = if ws.connected && !ws.effective_proxy.is_empty() {
        ws.effective_proxy.clone()
    } else if s.warp_mode == "proxy" && ws.connected {
        let port = if s.warp_proxy_port == 0 {
            40000
        } else {
            s.warp_proxy_port
        };
        format!("socks5h://127.0.0.1:{}", port)
    } else {
        String::new()
    };
    let res = crate::warp::verify_warp_connection(&proxy, &ws).await;
    Json(serde_json::to_value(res).unwrap_or_default())
}
