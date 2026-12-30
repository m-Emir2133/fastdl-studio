use crate::engine::http_segmented::{probe_http, run_http_download};
use crate::engine::media_ytdlp::{probe_media, run_media_download};
use crate::engine::EngineOutcome;
use crate::models::{
    detect_download_kind, filename_from_url, now_ts, sanitize_filename, AddDownloadRequest,
    AppSettings, CapturePrompt, Category, DownloadItem, DownloadKind, DownloadStatus,
    ProbeResponse,
};
use crate::platform::set_autostart;
use crate::storage::{load_downloads, load_settings, push_recent_dir, save_downloads, save_settings};
use crate::warp::{ensure_warp_connected, query_warp_status, toggle_warp, WarpStatus};
use chrono::Local;
use parking_lot::RwLock;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use tokio::runtime::Handle;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateItemOptions {
    pub save_dir: Option<String>,
    pub filename: Option<String>,
    pub quality: Option<String>,
    pub connections: Option<u8>,
    pub speed_limit_kbps: Option<u64>,
}

pub struct DownloadManager {
    rt: Handle,
    self_weak: RwLock<Weak<Self>>,
    items: RwLock<Vec<Arc<RwLock<DownloadItem>>>>,
    stop_flags: RwLock<HashMap<String, Arc<AtomicBool>>>,
    active_ids: RwLock<HashSet<String>>,
    settings: RwLock<AppSettings>,
    global_speed_kbps: Arc<AtomicU64>,
    pub queue_running: AtomicBool,
    dirty: AtomicBool,
    shutdown_flag: AtomicBool,
    last_schedule_min: RwLock<String>,
    pending_captures: RwLock<Vec<CapturePrompt>>,
    cached_warp: RwLock<WarpStatus>,
    on_restore_window: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    on_notify: RwLock<Option<Arc<dyn Fn(&str, &str) + Send + Sync>>>,
}

impl DownloadManager {
    pub fn new(rt: Handle) -> Arc<Self> {
        let settings = load_settings();
        let g_lim = settings.global_speed_limit_kbps;
        let loaded = load_downloads();
        let wrapped: Vec<Arc<RwLock<DownloadItem>>> =
            loaded.into_iter().map(|it| Arc::new(RwLock::new(it))).collect();

        let mgr = Arc::new(Self {
            rt,
            self_weak: RwLock::new(Weak::new()),
            items: RwLock::new(wrapped),
            stop_flags: RwLock::new(HashMap::new()),
            active_ids: RwLock::new(HashSet::new()),
            settings: RwLock::new(settings),
            global_speed_kbps: Arc::new(AtomicU64::new(g_lim)),
            queue_running: AtomicBool::new(false),
            dirty: AtomicBool::new(false),
            shutdown_flag: AtomicBool::new(false),
            last_schedule_min: RwLock::new(String::new()),
            pending_captures: RwLock::new(Vec::new()),
            cached_warp: RwLock::new(WarpStatus::default()),
            on_restore_window: RwLock::new(None),
            on_notify: RwLock::new(None),
        });
        *mgr.self_weak.write() = Arc::downgrade(&mgr);
        mgr.normalize_queue_orders();
        mgr.start_background_loops();
        mgr
    }

    pub fn set_ui_hooks(
        &self,
        restore_fn: Arc<dyn Fn() + Send + Sync>,
        notify_fn: Arc<dyn Fn(&str, &str) + Send + Sync>,
    ) {
        *self.on_restore_window.write() = Some(restore_fn);
        *self.on_notify.write() = Some(notify_fn);
    }

    fn notify(&self, title: &str, body: &str) {
        if !self.settings.read().notifications {
            return;
        }
        if let Some(ref f) = *self.on_notify.read() {
            f(title, body);
        }
    }

    pub fn restore_window(&self) {
        if let Some(ref f) = *self.on_restore_window.read() {
            f();
        }
    }

    fn start_background_loops(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.rt.spawn(async move {
            let mut ticks = 0u32;
            while let Some(mgr) = weak.upgrade() {
                if mgr.shutdown_flag.load(Ordering::Relaxed) {
                    break;
                }
                if ticks % 2 == 0 {
                    let s = mgr.get_settings();
                    let ws = query_warp_status(&s).await;
                    *mgr.cached_warp.write() = ws;
                }
                ticks = ticks.wrapping_add(1);
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if mgr.dirty.swap(false, Ordering::Relaxed) {
                    mgr.save_now();
                }
                mgr.check_scheduler();
            }
        });
    }

    pub fn get_cached_warp(&self) -> WarpStatus {
        self.cached_warp.read().clone()
    }

    pub fn effective_proxy_for(&self, item_use_warp: bool) -> String {
        let s = self.settings.read();
        if s.warp_enabled || item_use_warp {
            if s.warp_mode == "proxy" {
                let port = if s.warp_proxy_port == 0 {
                    40000
                } else {
                    s.warp_proxy_port
                };
                return format!("socks5h://127.0.0.1:{}", port);
            }
        }
        s.proxy.clone()
    }

    pub async fn refresh_warp_status(&self) -> WarpStatus {
        let s = self.get_settings();
        let ws = query_warp_status(&s).await;
        *self.cached_warp.write() = ws.clone();
        ws
    }

    pub async fn set_warp_state(
        &self,
        enable: bool,
        mode: Option<String>,
        proxy_port: Option<u16>,
    ) -> Result<WarpStatus, String> {
        let mut s = self.get_settings();
        s.warp_enabled = enable;
        if let Some(m) = mode {
            if m == "proxy" || m == "warp_doh" {
                s.warp_mode = m;
            }
        }
        if let Some(p) = proxy_port {
            if p >= 1024 {
                s.warp_proxy_port = p;
            }
        }
        self.update_settings(s.clone());
        let port = if s.warp_proxy_port == 0 {
            40000
        } else {
            s.warp_proxy_port
        };
        match toggle_warp(enable, &s.warp_mode, port, &s).await {
            Ok(ws) => {
                if enable && ws.warp_mode != s.warp_mode {
                    s.warp_mode = ws.warp_mode.clone();
                    self.update_settings(s);
                }
                *self.cached_warp.write() = ws.clone();
                Ok(ws)
            }
            Err(e) => {
                if enable {
                    s.warp_enabled = false;
                    self.update_settings(s);
                }
                let _ = self.refresh_warp_status().await;
                Err(e)
            }
        }
    }

    fn check_scheduler(&self) {
        let (enabled, start_hm, stop_hm) = {
            let s = self.settings.read();
            (
                s.schedule_enabled,
                s.schedule_start.trim().to_string(),
                s.schedule_stop.trim().to_string(),
            )
        };
        if !enabled {
            return;
        }
        let now_hm = Local::now().format("%H:%M").to_string();
        {
            let mut last = self.last_schedule_min.write();
            if *last == now_hm {
                return;
            }
            *last = now_hm.clone();
        }
        if !start_hm.is_empty() && now_hm == start_hm {
            self.start_queue();
        }
        if !stop_hm.is_empty() && now_hm == stop_hm {
            self.stop_queue();
        }
    }

    pub fn save_now(&self) {
        let snapshots: Vec<DownloadItem> = {
            let g = self.items.read();
            g.iter().map(|it| it.read().clone()).collect()
        };
        save_downloads(&snapshots);
    }

    pub fn get_settings(&self) -> AppSettings {
        self.settings.read().clone()
    }

    pub fn update_settings(&self, mut next: AppSettings) -> AppSettings {
        next.max_concurrent = next.max_concurrent.clamp(1, 10);
        next.default_connections = next.default_connections.clamp(1, 16);
        if next.download_dir.trim().is_empty() {
            next.download_dir = AppSettings::default().download_dir;
        }
        let prev_auto = self.settings.read().autostart;
        if next.autostart != prev_auto {
            set_autostart(next.autostart);
        }
        self.global_speed_kbps
            .store(next.global_speed_limit_kbps, Ordering::Relaxed);
        save_settings(&next);
        *self.settings.write() = next.clone();
        self.pump();
        next
    }

    pub fn resolve_save_dir(&self, custom_dir: &str, category: Category, use_subfolder: Option<bool>) -> String {
        let mut settings = self.settings.write();
        let custom_trimmed = custom_dir.trim();
        let base = if !custom_trimmed.is_empty() {
            push_recent_dir(&mut settings, custom_trimmed);
            save_settings(&settings);
            Path::new(custom_trimmed).to_path_buf()
        } else {
            Path::new(&settings.download_dir).to_path_buf()
        };

        let sub = use_subfolder.unwrap_or(settings.category_subfolders);
        let final_dir = if sub {
            base.join(category.subfolder_name())
        } else {
            base
        };
        let _ = std::fs::create_dir_all(&final_dir);
        final_dir.to_string_lossy().to_string()
    }

    pub async fn probe(&self, url: &str, referrer: &str, cookies: &str, ua: &str) -> ProbeResponse {
        let s_snap = self.get_settings();
        if s_snap.warp_enabled {
            let _ = ensure_warp_connected(&s_snap).await;
        }
        let proxy = self.effective_proxy_for(false);
        let kind = detect_download_kind(url, "", "", "");
        if kind == DownloadKind::Media {
            return probe_media(url, referrer, cookies, ua, &proxy).await;
        }
        let res = probe_http(url, referrer, cookies, ua, &proxy).await;
        if res.ok {
            return res;
        }
        // Fallback: if HTTP probe says it's HTML, try yt-dlp in case it's an embedded video page
        if res.error.contains("HTML") {
            let media_res = probe_media(url, referrer, cookies, ua, &proxy).await;
            if media_res.ok {
                return media_res;
            }
        }
        res
    }

    pub fn add_downloads(&self, req: AddDownloadRequest) -> Vec<DownloadItem> {
        let mut raw_urls: Vec<String> = Vec::new();
        for u in &req.urls {
            let t = u.trim();
            if t.starts_with("http://") || t.starts_with("https://") {
                raw_urls.push(t.to_string());
            }
        }
        if raw_urls.is_empty() && !req.url.trim().is_empty() {
            let t = req.url.trim();
            if t.starts_with("http://") || t.starts_with("https://") {
                raw_urls.push(t.to_string());
            }
        }
        if raw_urls.is_empty() {
            return Vec::new();
        }

        let single = raw_urls.len() == 1;
        let (def_conns, def_qual, def_warp) = {
            let s = self.settings.read();
            (s.default_connections, s.default_quality.clone(), s.warp_enabled)
        };

        let mut added = Vec::with_capacity(raw_urls.len());
        let mut any_pending = false;

        for u in raw_urls {
            let kind = match req.kind.as_str() {
                "http" => DownloadKind::Http,
                "media" => DownloadKind::Media,
                _ => detect_download_kind(&u, &req.source, &req.mime, &req.filename),
            };

            let quality = if !req.quality.trim().is_empty() {
                req.quality.clone()
            } else {
                def_qual.clone()
            };

            let mut filename = if single && !req.filename.trim().is_empty() {
                sanitize_filename(&req.filename)
            } else if kind == DownloadKind::Http {
                filename_from_url(&u)
            } else if single && !req.title.trim().is_empty() {
                let ext = if quality.contains("MP3") {
                    "mp3"
                } else if quality.contains("M4A") {
                    "m4a"
                } else {
                    "mp4"
                };
                format!("{}.{}", sanitize_filename(&req.title), ext)
            } else {
                String::new()
            };
            if !filename.is_empty() {
                filename = sanitize_filename(&filename);
            }

            let category = Category::from_str_opt(&req.category).unwrap_or_else(|| {
                let mut c = Category::from_filename(&filename);
                if c == Category::Other && kind == DownloadKind::Media {
                    c = if quality.contains("MP3") || quality.contains("M4A") {
                        Category::Music
                    } else {
                        Category::Video
                    };
                }
                c
            });

            let save_dir =
                self.resolve_save_dir(&req.save_dir, category, req.use_category_subfolder);
            let conns = req.connections.unwrap_or(def_conns).clamp(1, 16);
            let speed_lim = req.speed_limit_kbps.unwrap_or(0);

            let (status, queue_order) = match req.start_mode.as_str() {
                "queue_top" => {
                    self.shift_queue_down();
                    (DownloadStatus::Queued, 1)
                }
                "queue_bottom" => {
                    let next_ord = self.max_queue_order() + 1;
                    (DownloadStatus::Queued, next_ord)
                }
                "paused" => (DownloadStatus::Paused, 0),
                _ => {
                    any_pending = true;
                    (DownloadStatus::Pending, 0)
                }
            };

            let item = DownloadItem {
                id: Uuid::new_v4().simple().to_string()[..12].to_string(),
                url: u.clone(),
                final_url: String::new(),
                page_url: req.page_url.clone(),
                referrer: if req.referrer.is_empty() {
                    req.page_url.clone()
                } else {
                    req.referrer.clone()
                },
                cookies: req.cookies.clone(),
                user_agent: req.user_agent.clone(),
                kind,
                filename: filename.clone(),
                title: if single && !req.title.trim().is_empty() {
                    req.title.clone()
                } else {
                    filename
                },
                save_dir,
                category,
                quality,
                connections: conns,
                speed_limit_kbps: speed_lim,
                status,
                queue_order,
                total_size: if single && req.file_size > 0 {
                    req.file_size
                } else {
                    -1
                },
                downloaded: 0,
                resumable: false,
                segments: Vec::new(),
                stream_url: if single { req.stream_url.clone() } else { String::new() },
                use_warp: req.use_warp.unwrap_or(def_warp),
                error: String::new(),
                added_at: now_ts(),
                finished_at: 0,
                speed_bps: 0.0,
                eta_secs: 0.0,
                active_connections: 0,
                status_detail: String::new(),
            };

            added.push(item.clone());
            self.items.write().insert(0, Arc::new(RwLock::new(item)));
        }

        self.normalize_queue_orders();
        self.save_now();
        if any_pending || self.queue_running.load(Ordering::Relaxed) {
            self.pump();
        }
        added
    }

    pub fn push_capture_or_add(&self, prompt: CapturePrompt, auto_start: bool) -> String {
        let show_dialog =
            self.settings.read().show_capture_dialog && prompt.source == "capture";
        if show_dialog {
            let pid = prompt.id.clone();
            self.pending_captures.write().push(prompt);
            self.restore_window();
            return pid;
        }
        let req = AddDownloadRequest {
            urls: vec![prompt.url.clone()],
            url: prompt.url,
            filename: prompt.filename,
            save_dir: String::new(),
            use_category_subfolder: None,
            category: prompt.category.as_str().to_string(),
            kind: match prompt.kind {
                DownloadKind::Media => "media".to_string(),
                DownloadKind::Http => "http".to_string(),
            },
            quality: prompt.quality,
            connections: None,
            speed_limit_kbps: None,
            start_mode: if auto_start {
                "now".to_string()
            } else {
                "queue_bottom".to_string()
            },
            referrer: prompt.referrer,
            page_url: prompt.page_url,
            cookies: prompt.cookies,
            user_agent: prompt.user_agent,
            title: prompt.title,
            stream_url: prompt.stream_url,
            file_size: prompt.file_size,
            source: prompt.source,
            mime: prompt.mime,
            use_warp: None,
        };
        let items = self.add_downloads(req);
        items.first().map(|i| i.id.clone()).unwrap_or_default()
    }

    pub fn get_pending_captures(&self) -> Vec<CapturePrompt> {
        self.pending_captures.read().clone()
    }

    pub fn resolve_capture(&self, id: &str, accept_req: Option<AddDownloadRequest>) -> Vec<DownloadItem> {
        self.pending_captures.write().retain(|c| c.id != id);
        if let Some(req) = accept_req {
            return self.add_downloads(req);
        }
        Vec::new()
    }

    fn max_queue_order(&self) -> u32 {
        self.items
            .read()
            .iter()
            .filter_map(|it| {
                let g = it.read();
                if g.status == DownloadStatus::Queued {
                    Some(g.queue_order)
                } else {
                    None
                }
            })
            .max()
            .unwrap_or(0)
    }

    fn shift_queue_down(&self) {
        let g = self.items.read();
        for it in g.iter() {
            let mut w = it.write();
            if w.status == DownloadStatus::Queued {
                w.queue_order = w.queue_order.saturating_add(1);
            }
        }
    }

    fn normalize_queue_orders(&self) {
        let queued: Vec<Arc<RwLock<DownloadItem>>> = {
            let g = self.items.read();
            g.iter()
                .filter(|it| it.read().status == DownloadStatus::Queued)
                .cloned()
                .collect()
        };
        let mut with_key: Vec<(u32, i64, Arc<RwLock<DownloadItem>>)> = queued
            .into_iter()
            .map(|it| {
                let g = it.read();
                (
                    if g.queue_order == 0 {
                        u32::MAX
                    } else {
                        g.queue_order
                    },
                    g.added_at,
                    it.clone(),
                )
            })
            .collect();
        with_key.sort_by_key(|k| (k.0, k.1));
        for (idx, (_, _, it)) in with_key.into_iter().enumerate() {
            it.write().queue_order = (idx + 1) as u32;
        }
    }

    pub fn item_action(
        &self,
        id: &str,
        action: &str,
        opts: Option<UpdateItemOptions>,
    ) -> Result<(), String> {
        let target = {
            let g = self.items.read();
            g.iter().find(|it| it.read().id == id).cloned()
        }
        .ok_or_else(|| "İndirme bulunamadı.".to_string())?;

        match action {
            "resume" | "start" => {
                {
                    let mut w = target.write();
                    if matches!(w.status, DownloadStatus::Downloading | DownloadStatus::Completed) {
                        return Ok(());
                    }
                    w.error.clear();
                    w.queue_order = 0;
                    w.status = DownloadStatus::Pending;
                }
                self.normalize_queue_orders();
                self.dirty.store(true, Ordering::Relaxed);
                self.pump();
            }
            "pause" => {
                if let Some(flag) = self.stop_flags.read().get(id) {
                    flag.store(true, Ordering::Relaxed);
                    target.write().status_detail = "Duraklatılıyor...".to_string();
                } else {
                    let mut w = target.write();
                    if matches!(w.status, DownloadStatus::Pending | DownloadStatus::Queued) {
                        w.status = DownloadStatus::Paused;
                        w.queue_order = 0;
                    }
                }
                self.normalize_queue_orders();
                self.dirty.store(true, Ordering::Relaxed);
            }
            "enqueue" => {
                {
                    let mut w = target.write();
                    if matches!(w.status, DownloadStatus::Downloading | DownloadStatus::Completed) {
                        return Err("Aktif veya tamamlanmış öğe sıraya alınamaz.".to_string());
                    }
                    let next = self.max_queue_order() + 1;
                    w.status = DownloadStatus::Queued;
                    w.queue_order = next;
                    w.error.clear();
                }
                self.normalize_queue_orders();
                self.dirty.store(true, Ordering::Relaxed);
                if self.queue_running.load(Ordering::Relaxed) {
                    self.pump();
                }
            }
            "dequeue" => {
                {
                    let mut w = target.write();
                    if w.status == DownloadStatus::Queued {
                        w.status = DownloadStatus::Paused;
                        w.queue_order = 0;
                    }
                }
                self.normalize_queue_orders();
                self.dirty.store(true, Ordering::Relaxed);
            }
            "move_up" | "move_down" | "move_top" | "move_bottom" => {
                self.move_queue_item(id, action);
            }
            "update_options" => {
                let Some(o) = opts else {
                    return Err("Seçenekler eksik.".to_string());
                };
                let mut w = target.write();
                if w.status == DownloadStatus::Downloading {
                    return Err("İndirilirken seçenekler değiştirilemez, önce duraklatın.".to_string());
                }
                if let Some(ref new_dir) = o.save_dir {
                    let trimmed = new_dir.trim();
                    if !trimmed.is_empty() && trimmed != w.save_dir {
                        let _ = std::fs::create_dir_all(trimmed);
                        let old_part = w.part_path();
                        w.save_dir = trimmed.to_string();
                        if let (Some(op), Some(np)) = (old_part, w.part_path()) {
                            if op.is_file() {
                                let _ = std::fs::rename(op, np);
                            }
                        }
                        let mut s = self.settings.write();
                        push_recent_dir(&mut s, trimmed);
                        save_settings(&s);
                    }
                }
                if let Some(ref new_fn) = o.filename {
                    let safe = sanitize_filename(new_fn);
                    if !safe.is_empty() && safe != w.filename {
                        let old_part = w.part_path();
                        w.filename = safe;
                        w.category = Category::from_filename(&w.filename);
                        if let (Some(op), Some(np)) = (old_part, w.part_path()) {
                            if op.is_file() {
                                let _ = std::fs::rename(op, np);
                            }
                        }
                    }
                }
                if let Some(q) = o.quality {
                    if !q.trim().is_empty() {
                        w.quality = q;
                    }
                }
                if let Some(c) = o.connections {
                    w.connections = c.clamp(1, 16);
                }
                if let Some(lim) = o.speed_limit_kbps {
                    w.speed_limit_kbps = lim;
                }
                self.save_now();
            }
            _ => return Err(format!("Bilinmeyen işlem: {}", action)),
        }
        Ok(())
    }

    pub fn move_queue_item(&self, id: &str, dir: &str) {
        self.normalize_queue_orders();
        let mut ordered: Vec<(u32, String, Arc<RwLock<DownloadItem>>)> = {
            let g = self.items.read();
            g.iter()
                .filter_map(|it| {
                    let r = it.read();
                    if r.status == DownloadStatus::Queued {
                        Some((r.queue_order, r.id.clone(), it.clone()))
                    } else {
                        None
                    }
                })
                .collect()
        };
        ordered.sort_by_key(|x| x.0);
        let Some(pos) = ordered.iter().position(|x| x.1 == id) else {
            return;
        };
        match dir {
            "move_up" if pos > 0 => ordered.swap(pos, pos - 1),
            "move_down" if pos + 1 < ordered.len() => ordered.swap(pos, pos + 1),
            "move_top" if pos > 0 => {
                let el = ordered.remove(pos);
                ordered.insert(0, el);
            }
            "move_bottom" if pos + 1 < ordered.len() => {
                let el = ordered.remove(pos);
                ordered.push(el);
            }
            _ => return,
        }
        for (i, (_, _, it)) in ordered.into_iter().enumerate() {
            it.write().queue_order = (i + 1) as u32;
        }
        self.save_now();
    }

    pub fn reorder_queue(&self, ordered_ids: Vec<String>) {
        let mut next = 1u32;
        let g = self.items.read();
        let map: HashMap<String, Arc<RwLock<DownloadItem>>> = g
            .iter()
            .filter_map(|it| {
                let r = it.read();
                if r.status == DownloadStatus::Queued {
                    Some((r.id.clone(), it.clone()))
                } else {
                    None
                }
            })
            .collect();
        let mut seen = HashSet::new();
        for id in ordered_ids {
            if let Some(it) = map.get(&id) {
                it.write().queue_order = next;
                next += 1;
                seen.insert(id);
            }
        }
        let mut rest: Vec<Arc<RwLock<DownloadItem>>> = map
            .into_iter()
            .filter(|(k, _)| !seen.contains(k))
            .map(|(_, v)| v)
            .collect();
        rest.sort_by_key(|it| it.read().queue_order);
        for it in rest {
            it.write().queue_order = next;
            next += 1;
        }
        self.save_now();
    }

    pub fn start_queue(&self) {
        self.queue_running.store(true, Ordering::Relaxed);
        self.pump();
    }

    pub fn stop_queue(&self) {
        self.queue_running.store(false, Ordering::Relaxed);
    }

    pub fn pause_all(&self) {
        self.queue_running.store(false, Ordering::Relaxed);
        {
            let flags = self.stop_flags.read();
            for f in flags.values() {
                f.store(true, Ordering::Relaxed);
            }
        }
        {
            let g = self.items.read();
            for it in g.iter() {
                let mut w = it.write();
                if w.status == DownloadStatus::Pending {
                    w.status = DownloadStatus::Paused;
                }
            }
        }
        self.save_now();
    }

    pub fn resume_all_paused(&self) {
        {
            let g = self.items.read();
            for it in g.iter() {
                let mut w = it.write();
                if matches!(w.status, DownloadStatus::Paused | DownloadStatus::Error) {
                    w.error.clear();
                    w.status = DownloadStatus::Pending;
                }
            }
        }
        self.dirty.store(true, Ordering::Relaxed);
        self.pump();
    }

    pub fn delete_item(&self, id: &str, delete_file: bool) {
        if let Some(flag) = self.stop_flags.read().get(id) {
            flag.store(true, Ordering::Relaxed);
        }
        let removed = {
            let mut g = self.items.write();
            if let Some(pos) = g.iter().position(|it| it.read().id == id) {
                Some(g.remove(pos))
            } else {
                None
            }
        };
        if let Some(it) = removed {
            let snap = it.read().clone();
            if let Some(pp) = snap.part_path() {
                let _ = std::fs::remove_file(pp);
            }
            if delete_file {
                if let Some(fp) = snap.file_path() {
                    let _ = std::fs::remove_file(fp);
                }
            }
        }
        self.normalize_queue_orders();
        self.save_now();
    }

    pub fn clear_completed(&self) {
        self.items
            .write()
            .retain(|it| it.read().status != DownloadStatus::Completed);
        self.save_now();
    }

    pub fn pump(&self) {
        if self.shutdown_flag.load(Ordering::Relaxed) {
            return;
        }
        let max_conc = self.settings.read().max_concurrent.max(1);
        let mut to_spawn: Vec<Arc<RwLock<DownloadItem>>> = Vec::new();

        {
            let mut active = self.active_ids.write();
            if active.len() >= max_conc {
                return;
            }
            let items_g = self.items.read();

            // 1) Start Pending items first (oldest added first)
            let mut pending: Vec<Arc<RwLock<DownloadItem>>> = items_g
                .iter()
                .filter(|it| {
                    let r = it.read();
                    r.status == DownloadStatus::Pending && !active.contains(&r.id)
                })
                .cloned()
                .collect();
            pending.sort_by_key(|it| it.read().added_at);

            for it in pending {
                if active.len() >= max_conc {
                    break;
                }
                let id = {
                    let mut w = it.write();
                    w.status = DownloadStatus::Downloading;
                    w.error.clear();
                    w.id.clone()
                };
                active.insert(id);
                to_spawn.push(it);
            }

            // 2) If queue is running and slots remain, pop lowest queue_order item
            if self.queue_running.load(Ordering::Relaxed) && active.len() < max_conc {
                let mut queued: Vec<Arc<RwLock<DownloadItem>>> = items_g
                    .iter()
                    .filter(|it| {
                        let r = it.read();
                        r.status == DownloadStatus::Queued && !active.contains(&r.id)
                    })
                    .cloned()
                    .collect();
                queued.sort_by_key(|it| it.read().queue_order);

                for it in queued {
                    if active.len() >= max_conc {
                        break;
                    }
                    let id = {
                        let mut w = it.write();
                        w.status = DownloadStatus::Downloading;
                        w.queue_order = 0;
                        w.error.clear();
                        w.id.clone()
                    };
                    active.insert(id);
                    to_spawn.push(it);
                }
            }
        }

        if !to_spawn.is_empty() {
            self.normalize_queue_orders();
        }

        for it in to_spawn {
            self.spawn_worker(it);
        }
    }

    fn spawn_worker(&self, item_lock: Arc<RwLock<DownloadItem>>) {
        let Some(mgr) = self.self_weak.read().upgrade() else {
            return;
        };
        let id = item_lock.read().id.clone();
        let stop_flag = Arc::new(AtomicBool::new(false));
        self.stop_flags
            .write()
            .insert(id.clone(), stop_flag.clone());

        let (use_aria2, cookie_browser, settings_snap) = {
            let s = self.settings.read();
            (s.use_aria2, s.cookie_browser.clone(), s.clone())
        };
        let (kind, item_use_warp) = {
            let r = item_lock.read();
            (r.kind, r.use_warp)
        };
        let proxy = self.effective_proxy_for(item_use_warp);
        let want_warp = settings_snap.warp_enabled || item_use_warp;
        let g_lim = self.global_speed_kbps.clone();
        let mgr_tick = Arc::downgrade(&mgr);
        let on_tick: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let Some(m) = mgr_tick.upgrade() {
                m.dirty.store(true, Ordering::Relaxed);
            }
        });

        self.rt.spawn(async move {
            if want_warp {
                item_lock.write().status_detail = "WARP tüneli bağlanıyor...".to_string();
                on_tick();
                if let Err(e) = ensure_warp_connected(&settings_snap).await {
                    let mut w = item_lock.write();
                    w.status = DownloadStatus::Error;
                    w.error = format!("WARP bağlanamadı: {}", e);
                    w.status_detail.clear();
                    mgr.stop_flags.write().remove(&id);
                    mgr.active_ids.write().remove(&id);
                    mgr.save_now();
                    mgr.pump();
                    return;
                }
            }

            let outcome = match kind {
                DownloadKind::Http => {
                    run_http_download(item_lock.clone(), stop_flag.clone(), g_lim, proxy, on_tick).await
                }
                DownloadKind::Media => {
                    run_media_download(
                        item_lock.clone(),
                        stop_flag.clone(),
                        g_lim,
                        proxy,
                        use_aria2,
                        cookie_browser,
                        on_tick,
                    )
                    .await
                }
            };

            let display = item_lock.read().display_name();
            match outcome {
                EngineOutcome::Completed => {
                    let save_dir = item_lock.read().save_dir.clone();
                    mgr.notify(
                        "✅ İndirme Tamamlandı!",
                        &format!("\"{}\" kaydedildi: {}", display, save_dir),
                    );
                }
                EngineOutcome::Paused => {
                    let mut w = item_lock.write();
                    if w.status == DownloadStatus::Downloading {
                        w.status = DownloadStatus::Paused;
                    }
                    w.speed_bps = 0.0;
                    w.eta_secs = 0.0;
                    w.active_connections = 0;
                    w.status_detail.clear();
                }
                EngineOutcome::Error(err) => {
                    {
                        let mut w = item_lock.write();
                        w.status = DownloadStatus::Error;
                        w.error = err.clone();
                        w.speed_bps = 0.0;
                        w.eta_secs = 0.0;
                        w.active_connections = 0;
                        w.status_detail.clear();
                    }
                    mgr.notify("⚠️ İndirme Hatası", &format!("{}: {}", display, err));
                }
            }

            mgr.stop_flags.write().remove(&id);
            mgr.active_ids.write().remove(&id);
            mgr.save_now();
            mgr.pump();
        });
    }

    pub fn snapshot_items(&self) -> Vec<DownloadItem> {
        self.items.read().iter().map(|it| it.read().clone()).collect()
    }

    pub fn get_extension_status(&self) -> serde_json::Value {
        let items = self.snapshot_items();
        let active: Vec<&DownloadItem> = items
            .iter()
            .filter(|i| i.status == DownloadStatus::Downloading)
            .collect();
        if active.is_empty() {
            return serde_json::json!({
                "downloading": false,
                "active_count": 0,
                "progress": { "status": "idle", "percent": 0.0, "speed": "" }
            });
        }
        let avg_pct: f64 =
            active.iter().map(|i| i.progress_ratio() * 100.0).sum::<f64>() / active.len() as f64;
        let tot_spd: f64 = active.iter().map(|i| i.speed_bps).sum();
        serde_json::json!({
            "downloading": true,
            "active_count": active.len(),
            "progress": {
                "status": "downloading",
                "percent": (avg_pct * 10.0).round() / 10.0,
                "speed": format_speed_tr(tot_spd),
                "title": active[0].display_name(),
            }
        })
    }

    pub fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::Relaxed);
        {
            let flags = self.stop_flags.read();
            for f in flags.values() {
                f.store(true, Ordering::Relaxed);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
        {
            let g = self.items.read();
            for it in g.iter() {
                let mut w = it.write();
                if matches!(w.status, DownloadStatus::Downloading | DownloadStatus::Pending) {
                    w.status = DownloadStatus::Paused;
                    w.speed_bps = 0.0;
                    w.eta_secs = 0.0;
                    w.active_connections = 0;
                    w.status_detail.clear();
                }
            }
        }
        self.save_now();
    }
}

pub fn format_speed_tr(bps: f64) -> String {
    if bps <= 0.0 {
        return String::new();
    }
    if bps >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", bps / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB/s", bps / 1024.0)
    }
}
