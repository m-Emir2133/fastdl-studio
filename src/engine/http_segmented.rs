use crate::engine::EngineOutcome;
use crate::models::{
    filename_from_url, now_ts, sanitize_filename, unique_path, Category, DownloadItem,
    DownloadKind, DownloadStatus, ProbeResponse, Segment,
};
use futures_util::StreamExt;
use parking_lot::{Mutex, RwLock};
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, ACCEPT_ENCODING, ACCEPT_LANGUAGE, CONNECTION, COOKIE, RANGE,
    REFERER, USER_AGENT,
};
use std::collections::HashSet;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36";
const MIN_SEGMENT: u64 = 1024 * 1024; // 1 MB min per starting segment
const MIN_SPLIT: u64 = 2 * 1024 * 1024; // 2 MB min remaining to steal/split
const MAX_RETRIES: u32 = 6;

fn build_client(proxy: &str) -> Result<reqwest::Client, String> {
    let mut b = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::limited(10));
    let p = proxy.trim();
    if !p.is_empty() {
        let px = reqwest::Proxy::all(p).map_err(|e| format!("Geçersiz proxy: {}", e))?;
        b = b.proxy(px);
    }
    b.build()
        .map_err(|e| format!("HTTP istemcisi kurulamadı: {}", e))
}

fn build_headers(ua: &str, referrer: &str, cookies: &str, range: Option<String>) -> HeaderMap {
    let mut h = HeaderMap::new();
    let ua_val = if ua.trim().is_empty() {
        DEFAULT_UA
    } else {
        ua.trim()
    };
    if let Ok(v) = HeaderValue::from_str(ua_val) {
        h.insert(USER_AGENT, v);
    }
    h.insert(ACCEPT, HeaderValue::from_static("*/*"));
    h.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("tr-TR,tr;q=0.9,en-US;q=0.8,en;q=0.7"),
    );
    h.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    h.insert(CONNECTION, HeaderValue::from_static("keep-alive"));
    if !referrer.trim().is_empty() {
        if let Ok(v) = HeaderValue::from_str(referrer.trim()) {
            h.insert(REFERER, v);
        }
    }
    if !cookies.trim().is_empty() {
        if let Ok(v) = HeaderValue::from_str(cookies.trim()) {
            h.insert(COOKIE, v);
        }
    }
    if let Some(rng) = range {
        if let Ok(v) = HeaderValue::from_str(&rng) {
            h.insert(RANGE, v);
        }
    }
    h
}

fn parse_content_disposition(cd: &str) -> String {
    if cd.trim().is_empty() {
        return String::new();
    }
    let low = cd.to_ascii_lowercase();
    if let Some(idx) = low.find("filename*=") {
        let rest = &cd[idx + 10..];
        let seg = rest.split(';').next().unwrap_or("").trim().trim_matches('"');
        if let Some((_, val)) = seg.split_once("''") {
            if let Ok(dec) = urlencoding::decode(val) {
                return sanitize_filename(&dec);
            }
        }
    }
    if let Some(idx) = low.find("filename=") {
        let rest = &cd[idx + 9..];
        let seg = rest.split(';').next().unwrap_or("").trim().trim_matches('"');
        if !seg.is_empty() {
            return sanitize_filename(seg);
        }
    }
    String::new()
}

fn ext_from_content_type(ctype: &str) -> &'static str {
    let base = ctype.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match base.as_str() {
        "application/zip" | "application/x-zip-compressed" => ".zip",
        "application/x-rar-compressed" | "application/vnd.rar" => ".rar",
        "application/x-7z-compressed" => ".7z",
        "application/gzip" | "application/x-gzip" => ".gz",
        "application/x-tar" => ".tar",
        "application/pdf" => ".pdf",
        "application/x-msdownload" | "application/vnd.microsoft.portable-executable" => ".exe",
        "application/vnd.android.package-archive" => ".apk",
        "video/mp4" => ".mp4",
        "video/webm" => ".webm",
        "video/x-matroska" => ".mkv",
        "audio/mpeg" => ".mp3",
        "audio/mp4" => ".m4a",
        "audio/wav" | "audio/x-wav" => ".wav",
        "audio/flac" => ".flac",
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        _ => "",
    }
}

pub async fn probe_http(
    url: &str,
    referrer: &str,
    cookies: &str,
    ua: &str,
    proxy: &str,
) -> ProbeResponse {
    let mut out = ProbeResponse {
        ok: false,
        url: url.to_string(),
        final_url: url.to_string(),
        kind: DownloadKind::Http,
        filename: filename_from_url(url),
        title: String::new(),
        category: Category::Other,
        total_size: -1,
        resumable: false,
        duration_secs: None,
        uploader: String::new(),
        formats: Vec::new(),
        error: String::new(),
    };

    let client = match build_client(proxy) {
        Ok(c) => c,
        Err(e) => {
            out.error = e;
            return out;
        }
    };

    let resp = match client
        .get(url)
        .headers(build_headers(ua, referrer, cookies, Some("bytes=0-0".to_string())))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            out.error = format!("Sunucuya bağlanılamadı: {}", e);
            return out;
        }
    };

    let status = resp.status();
    if status.is_client_error() || status.is_server_error() {
        out.error = format!("Sunucu HTTP {} hatası döndürdü.", status.as_u16());
        return out;
    }

    let final_url = resp.url().to_string();
    let headers = resp.headers().clone();
    let ctype = headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut url_name = filename_from_url(&final_url);
    if url_name.is_empty() {
        url_name = filename_from_url(url);
    }

    let cd = headers
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let cd_name = parse_content_disposition(cd);

    let mut chosen = if !cd_name.is_empty() {
        cd_name
    } else if !url_name.is_empty() {
        url_name
    } else {
        "indirme".to_string()
    };
    chosen = sanitize_filename(&chosen);

    if Path::new(&chosen).extension().is_none() {
        let ext = ext_from_content_type(&ctype);
        if !ext.is_empty() {
            chosen.push_str(ext);
        }
    }

    let ext_low = Path::new(&chosen)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let looks_like_page = ext_low.is_empty() || matches!(ext_low.as_str(), "html" | "htm" | "php" | "aspx");
    if ctype.contains("text/html") && looks_like_page && cd.is_empty() {
        out.error = "Sunucu doğrudan dosya yerine web sayfası (HTML) döndürdü.".to_string();
        out.final_url = final_url;
        return out;
    }

    let mut total: i64 = -1;
    let mut resumable = false;

    if status.as_u16() == 206 {
        if let Some(cr) = headers.get(reqwest::header::CONTENT_RANGE).and_then(|v| v.to_str().ok()) {
            if let Some((_, tot_str)) = cr.rsplit_once('/') {
                if let Ok(n) = tot_str.trim().parse::<i64>() {
                    total = n;
                    resumable = true;
                }
            }
        }
    }
    if total < 0 {
        if let Some(cl) = headers.get(reqwest::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()) {
            if let Ok(n) = cl.trim().parse::<i64>() {
                total = n;
            }
        }
        if let Some(ar) = headers.get(reqwest::header::ACCEPT_RANGES).and_then(|v| v.to_str().ok()) {
            if ar.to_ascii_lowercase().contains("bytes") {
                resumable = total > 0;
            }
        }
    }

    out.ok = true;
    out.final_url = final_url;
    out.filename = chosen.clone();
    out.title = chosen.clone();
    out.category = Category::from_filename(&chosen);
    out.total_size = total;
    out.resumable = resumable && total > 0;
    out
}

struct SegmentCoordinator {
    segments: Vec<Segment>,
    assigned: HashSet<usize>,
    fatal_error: Option<String>,
    total_downloaded: u64,
}

impl SegmentCoordinator {
    fn acquire_next(&mut self) -> Option<usize> {
        for (idx, seg) in self.segments.iter().enumerate() {
            let cap = seg.end.saturating_sub(seg.start) + 1;
            if seg.downloaded < cap && !self.assigned.contains(&idx) {
                self.assigned.insert(idx);
                return Some(idx);
            }
        }
        // Work stealing: split largest remaining segment in half
        let mut best_idx: Option<usize> = None;
        let mut best_rem = MIN_SPLIT;
        for (idx, seg) in self.segments.iter().enumerate() {
            let cur_pos = seg.start + seg.downloaded;
            if cur_pos <= seg.end {
                let rem = seg.end - cur_pos + 1;
                if rem > best_rem {
                    best_rem = rem;
                    best_idx = Some(idx);
                }
            }
        }
        if let Some(b_idx) = best_idx {
            let seg = &mut self.segments[b_idx];
            let cur_pos = seg.start + seg.downloaded;
            let rem = seg.end - cur_pos + 1;
            let half = rem / 2;
            if half >= MIN_SEGMENT {
                let new_start = cur_pos + half;
                let new_end = seg.end;
                seg.end = new_start - 1;
                let new_idx = self.segments.len();
                self.segments.push(Segment {
                    start: new_start,
                    end: new_end,
                    downloaded: 0,
                });
                self.assigned.insert(new_idx);
                return Some(new_idx);
            }
        }
        None
    }
}

struct Throttle {
    next_ready: tokio::sync::Mutex<Instant>,
}

impl Throttle {
    fn new() -> Self {
        Self {
            next_ready: tokio::sync::Mutex::new(Instant::now()),
        }
    }

    async fn wait(&self, bytes: usize, limit_kbps: u64) {
        if limit_kbps == 0 || bytes == 0 {
            return;
        }
        let bps = (limit_kbps as f64) * 1024.0;
        let need = Duration::from_secs_f64((bytes as f64) / bps);
        let sleep_until = {
            let mut guard = self.next_ready.lock().await;
            let now = Instant::now();
            let base = if *guard > now { *guard } else { now };
            let target = base + need;
            // Prevent excessive drift
            *guard = if target > now + Duration::from_secs(2) {
                now + Duration::from_secs(1)
            } else {
                target
            };
            target
        };
        let now = Instant::now();
        if sleep_until > now {
            tokio::time::sleep(sleep_until - now).await;
        }
    }
}

pub async fn run_http_download(
    item_lock: Arc<RwLock<DownloadItem>>,
    stop_flag: Arc<AtomicBool>,
    global_speed_kbps: Arc<AtomicU64>,
    proxy: String,
    on_tick: Arc<dyn Fn() + Send + Sync>,
) -> EngineOutcome {
    let snapshot = {
        let mut guard = item_lock.write();
        guard.status_detail = "Bağlanılıyor...".to_string();
        guard.clone()
    };
    on_tick();

    let client = match build_client(&proxy) {
        Ok(c) => c,
        Err(e) => return EngineOutcome::Error(e),
    };

    // Determine whether we can resume existing segments or must probe first
    let has_valid_part = !snapshot.segments.is_empty()
        && snapshot.total_size > 0
        && snapshot
            .part_path()
            .map(|p| p.is_file())
            .unwrap_or(false);

    if !has_valid_part {
        let probe = probe_http(
            &snapshot.url,
            &snapshot.referrer,
            &snapshot.cookies,
            &snapshot.user_agent,
            &proxy,
        )
        .await;
        if stop_flag.load(Ordering::Relaxed) {
            return EngineOutcome::Paused;
        }
        if !probe.ok {
            return EngineOutcome::Error(probe.error);
        }

        let mut guard = item_lock.write();
        guard.final_url = probe.final_url;
        if guard.filename.is_empty() {
            guard.filename = probe.filename;
            guard.category = Category::from_filename(&guard.filename);
        }
        if probe.total_size > 0 {
            guard.total_size = probe.total_size;
        }
        guard.resumable = probe.resumable;
    }

    if stop_flag.load(Ordering::Relaxed) {
        return EngineOutcome::Paused;
    }

    // Prepare target dir & segments
    let (target_url, part_path, final_path, total_size, resumable, init_segs, item_limit_kbps, conns, ua, referrer, cookies) = {
        let mut guard = item_lock.write();
        if let Err(e) = std::fs::create_dir_all(&guard.save_dir) {
            return EngineOutcome::Error(format!("Kayıt klasörü oluşturulamadı: {}", e));
        }

        let cur_file = guard
            .file_path()
            .unwrap_or_else(|| Path::new(&guard.save_dir).join("indirme"));
        let cur_part = std::path::PathBuf::from(format!("{}.fvdpart", cur_file.to_string_lossy()));

        if cur_file.exists() && !cur_part.exists() {
            let uniq = unique_path(&cur_file);
            if let Some(name) = uniq.file_name().and_then(|n| n.to_str()) {
                guard.filename = name.to_string();
            }
        }

        let part_p = guard
            .part_path()
            .unwrap_or_else(|| Path::new(&guard.save_dir).join("indirme.fvdpart"));
        let final_p = guard
            .file_path()
            .unwrap_or_else(|| Path::new(&guard.save_dir).join("indirme"));

        let resume_ok = !guard.segments.is_empty()
            && guard.total_size > 0
            && part_p.is_file()
            && guard
                .segments
                .iter()
                .map(|s| s.end.saturating_sub(s.start) + 1)
                .sum::<u64>()
                == guard.total_size as u64;

        if !resume_ok {
            if guard.resumable && guard.total_size > 0 {
                let total_u = guard.total_size as u64;
                let max_by_size = (total_u / MIN_SEGMENT).max(1) as u8;
                let n_conn = guard.connections.clamp(1, 16).min(max_by_size).max(1);
                let seg_size = total_u / n_conn as u64;
                let mut segs = Vec::with_capacity(n_conn as usize);
                for i in 0..n_conn {
                    let start = (i as u64) * seg_size;
                    let end = if i == n_conn - 1 {
                        total_u - 1
                    } else {
                        ((i as u64) + 1) * seg_size - 1
                    };
                    segs.push(Segment {
                        start,
                        end,
                        downloaded: 0,
                    });
                }
                guard.segments = segs;
                guard.downloaded = 0;

                match std::fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&part_p)
                {
                    Ok(f) => {
                        if let Err(e) = f.set_len(total_u) {
                            return EngineOutcome::Error(format!("Disk alanı ayrılamadı: {}", e));
                        }
                    }
                    Err(e) => {
                        return EngineOutcome::Error(format!("Geçici dosya oluşturulamadı: {}", e));
                    }
                }
            } else {
                guard.segments.clear();
                guard.downloaded = 0;
            }
        } else {
            guard.downloaded = guard.segments.iter().map(|s| s.downloaded).sum();
        }

        guard.status_detail = String::new();
        let u = if !guard.final_url.is_empty() {
            guard.final_url.clone()
        } else {
            guard.url.clone()
        };
        (
            u,
            part_p,
            final_p,
            guard.total_size,
            guard.resumable,
            guard.segments.clone(),
            guard.speed_limit_kbps,
            guard.connections.clamp(1, 16),
            guard.user_agent.clone(),
            guard.referrer.clone(),
            guard.cookies.clone(),
        )
    };
    on_tick();

    let downloaded_atomic = Arc::new(AtomicU64::new(
        init_segs.iter().map(|s| s.downloaded).sum::<u64>(),
    ));
    let coord = Arc::new(Mutex::new(SegmentCoordinator {
        segments: init_segs,
        assigned: HashSet::new(),
        fatal_error: None,
        total_downloaded: downloaded_atomic.load(Ordering::Relaxed),
    }));
    let throttle = Arc::new(Throttle::new());

    // Background telemetry updater
    let meter_stop = Arc::new(AtomicBool::new(false));
    let meter_handle = {
        let stop_m = meter_stop.clone();
        let dl_a = downloaded_atomic.clone();
        let item_m = item_lock.clone();
        let coord_m = coord.clone();
        let tick_m = on_tick.clone();
        tokio::spawn(async move {
            let mut last_bytes = dl_a.load(Ordering::Relaxed);
            let mut last_t = Instant::now();
            let mut ema = 0.0f64;
            while !stop_m.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(350)).await;
                if stop_m.load(Ordering::Relaxed) {
                    break;
                }
                let now = Instant::now();
                let dt = now.duration_since(last_t).as_secs_f64().max(0.001);
                let cur = dl_a.load(Ordering::Relaxed);
                let inst = (cur.saturating_sub(last_bytes) as f64) / dt;
                ema = if ema <= 0.0 { inst } else { 0.65 * ema + 0.35 * inst };
                last_bytes = cur;
                last_t = now;

                let (segs_snap, active_c) = {
                    let c = coord_m.lock();
                    let a = if c.segments.is_empty() {
                        1u8
                    } else {
                        c.assigned.len() as u8
                    };
                    (c.segments.clone(), a)
                };

                {
                    let mut guard = item_m.write();
                    guard.downloaded = cur;
                    if !segs_snap.is_empty() {
                        guard.segments = segs_snap;
                    }
                    guard.speed_bps = ema;
                    guard.active_connections = active_c;
                    guard.eta_secs = if guard.total_size > 0 && ema > 1.0 {
                        ((guard.total_size as u64).saturating_sub(cur) as f64) / ema
                    } else {
                        0.0
                    };
                }
                tick_m();
            }
        })
    };

    if resumable && total_size > 0 {
        let n_workers = conns.min(coord.lock().segments.len().max(1) as u8).max(1);
        let mut handles = Vec::with_capacity(n_workers as usize);
        for _ in 0..n_workers {
            let c_client = client.clone();
            let c_url = target_url.clone();
            let c_part = part_path.clone();
            let c_coord = coord.clone();
            let c_dl = downloaded_atomic.clone();
            let c_stop = stop_flag.clone();
            let c_thr = throttle.clone();
            let c_g_lim = global_speed_kbps.clone();
            let c_ua = ua.clone();
            let c_ref = referrer.clone();
            let c_ck = cookies.clone();

            handles.push(tokio::spawn(async move {
                let mut file = match std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&c_part)
                {
                    Ok(f) => f,
                    Err(e) => {
                        c_coord.lock().fatal_error = Some(format!("Dosya açılamadı: {}", e));
                        return;
                    }
                };

                loop {
                    if c_stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let idx_opt = {
                        let mut cg = c_coord.lock();
                        if cg.fatal_error.is_some() {
                            None
                        } else {
                            cg.acquire_next()
                        }
                    };
                    let Some(idx) = idx_opt else {
                        return;
                    };

                    let mut retries = 0u32;
                    'seg_loop: loop {
                        if c_stop.load(Ordering::Relaxed) {
                            break 'seg_loop;
                        }
                        let (start_byte, end_byte) = {
                            let cg = c_coord.lock();
                            let seg = &cg.segments[idx];
                            (seg.start + seg.downloaded, seg.end)
                        };
                        if start_byte > end_byte {
                            break 'seg_loop;
                        }

                        let hdrs = build_headers(
                            &c_ua,
                            &c_ref,
                            &c_ck,
                            Some(format!("bytes={}-{}", start_byte, end_byte)),
                        );
                        let resp_res = c_client.get(&c_url).headers(hdrs).send().await;
                        let resp = match resp_res {
                            Ok(r) => {
                                if !matches!(r.status().as_u16(), 200 | 206) {
                                    retries += 1;
                                    if retries > MAX_RETRIES {
                                        c_coord.lock().fatal_error =
                                            Some(format!("Sunucu HTTP {} döndürdü.", r.status().as_u16()));
                                        break 'seg_loop;
                                    }
                                    tokio::time::sleep(Duration::from_millis(450 * retries as u64)).await;
                                    continue;
                                }
                                r
                            }
                            Err(e) => {
                                retries += 1;
                                if retries > MAX_RETRIES {
                                    c_coord.lock().fatal_error =
                                        Some(format!("Parça bağlantı hatası: {}", e));
                                    break 'seg_loop;
                                }
                                tokio::time::sleep(Duration::from_millis(500 * retries as u64)).await;
                                continue;
                            }
                        };

                        let mut stream = resp.bytes_stream();
                        let mut stream_err = false;
                        while let Some(chunk_res) = stream.next().await {
                            if c_stop.load(Ordering::Relaxed) {
                                break 'seg_loop;
                            }
                            let chunk = match chunk_res {
                                Ok(b) => b,
                                Err(_) => {
                                    stream_err = true;
                                    break;
                                }
                            };
                            if chunk.is_empty() {
                                continue;
                            }

                            let g_lim = c_g_lim.load(Ordering::Relaxed);
                            let eff_lim = match (item_limit_kbps, g_lim) {
                                (0, 0) => 0,
                                (a, 0) => a,
                                (0, b) => b,
                                (a, b) => a.min(b),
                            };
                            if eff_lim > 0 {
                                c_thr.wait(chunk.len(), eff_lim).await;
                            }

                            let (write_pos, slice_len) = {
                                let cg = c_coord.lock();
                                let seg = &cg.segments[idx];
                                let cur_pos = seg.start + seg.downloaded;
                                if cur_pos > seg.end {
                                    (cur_pos, 0usize)
                                } else {
                                    let need = (seg.end - cur_pos + 1) as usize;
                                    (cur_pos, chunk.len().min(need))
                                }
                            };
                            if slice_len == 0 {
                                break 'seg_loop;
                            }

                            if file.seek(SeekFrom::Start(write_pos)).is_err()
                                || file.write_all(&chunk[..slice_len]).is_err()
                            {
                                c_coord.lock().fatal_error =
                                    Some("Diske yazma hatası (yer yetersiz olabilir).".to_string());
                                break 'seg_loop;
                            }

                            let done = {
                                let mut cg = c_coord.lock();
                                let finished_seg = {
                                    let seg = &mut cg.segments[idx];
                                    seg.downloaded += slice_len as u64;
                                    (seg.start + seg.downloaded) > seg.end
                                };
                                cg.total_downloaded += slice_len as u64;
                                c_dl.store(cg.total_downloaded, Ordering::Relaxed);
                                finished_seg
                            };
                            if done {
                                break 'seg_loop;
                            }
                        }

                        if c_stop.load(Ordering::Relaxed) {
                            break 'seg_loop;
                        }
                        let still_needed = {
                            let cg = c_coord.lock();
                            let seg = &cg.segments[idx];
                            (seg.start + seg.downloaded) <= seg.end
                        };
                        if !still_needed {
                            break 'seg_loop;
                        }
                        if stream_err || still_needed {
                            retries += 1;
                            if retries > MAX_RETRIES {
                                c_coord.lock().fatal_error =
                                    Some("Bağlantı erken kapandı, tekrar denenebilir.".to_string());
                                break 'seg_loop;
                            }
                            tokio::time::sleep(Duration::from_millis(500 * retries as u64)).await;
                        }
                    }

                    c_coord.lock().assigned.remove(&idx);
                }
            }));
        }

        for h in handles {
            let _ = h.await;
        }
    } else {
        // Fallback single stream (server does not support Range)
        let hdrs = build_headers(&ua, &referrer, &cookies, None);
        match client.get(&target_url).headers(hdrs).send().await {
            Ok(resp) => {
                if resp.status().is_client_error() || resp.status().is_server_error() {
                    coord.lock().fatal_error =
                        Some(format!("Sunucu HTTP {} döndürdü.", resp.status().as_u16()));
                } else {
                    if let Some(cl) = resp
                        .headers()
                        .get(reqwest::header::CONTENT_LENGTH)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.parse::<i64>().ok())
                    {
                        item_lock.write().total_size = cl;
                    }
                    match std::fs::File::create(&part_path) {
                        Ok(mut file) => {
                            let mut stream = resp.bytes_stream();
                            let mut dl_sum = 0u64;
                            while let Some(chunk_res) = stream.next().await {
                                if stop_flag.load(Ordering::Relaxed) {
                                    break;
                                }
                                match chunk_res {
                                    Ok(chunk) => {
                                        let g_lim = global_speed_kbps.load(Ordering::Relaxed);
                                        let eff_lim = match (item_limit_kbps, g_lim) {
                                            (0, 0) => 0,
                                            (a, 0) => a,
                                            (0, b) => b,
                                            (a, b) => a.min(b),
                                        };
                                        if eff_lim > 0 {
                                            throttle.wait(chunk.len(), eff_lim).await;
                                        }
                                        if let Err(e) = file.write_all(&chunk) {
                                            coord.lock().fatal_error =
                                                Some(format!("Diske yazma hatası: {}", e));
                                            break;
                                        }
                                        dl_sum += chunk.len() as u64;
                                        downloaded_atomic.store(dl_sum, Ordering::Relaxed);
                                    }
                                    Err(e) => {
                                        coord.lock().fatal_error =
                                            Some(format!("Akış kesildi: {}", e));
                                        break;
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            coord.lock().fatal_error =
                                Some(format!("Dosya oluşturulamadı: {}", e));
                        }
                    }
                }
            }
            Err(e) => {
                coord.lock().fatal_error = Some(format!("Bağlantı hatası: {}", e));
            }
        }
    }

    meter_stop.store(true, Ordering::Relaxed);
    let _ = meter_handle.await;

    // Persist final segment snapshot onto item
    let fatal_err = {
        let cg = coord.lock();
        let mut guard = item_lock.write();
        if !cg.segments.is_empty() {
            guard.segments = cg.segments.clone();
        }
        guard.downloaded = downloaded_atomic.load(Ordering::Relaxed);
        guard.speed_bps = 0.0;
        guard.eta_secs = 0.0;
        guard.active_connections = 0;
        cg.fatal_error.clone()
    };

    if stop_flag.load(Ordering::Relaxed) {
        return EngineOutcome::Paused;
    }

    if let Some(err) = fatal_err {
        return EngineOutcome::Error(err);
    }

    if resumable {
        let cg = coord.lock();
        let rem: u64 = cg
            .segments
            .iter()
            .map(|s| (s.end - s.start + 1).saturating_sub(s.downloaded))
            .sum();
        if rem > 0 {
            return EngineOutcome::Error(
                "Bazı parçalar tamamlanamadı, Devam Et ile tamamlayabilirsiniz.".to_string(),
            );
        }
    }

    // Rename .fvdpart to final path atomically
    let mut final_target = final_path;
    if final_target.exists() {
        final_target = unique_path(&final_target);
    }
    if part_path.is_file() {
        if let Err(e) = std::fs::rename(&part_path, &final_target) {
            return EngineOutcome::Error(format!("Dosya yeniden adlandırılamadı: {}", e));
        }
    }

    let final_size = std::fs::metadata(&final_target)
        .map(|m| m.len())
        .unwrap_or(downloaded_atomic.load(Ordering::Relaxed));

    {
        let mut guard = item_lock.write();
        if let Some(name) = final_target.file_name().and_then(|n| n.to_str()) {
            guard.filename = name.to_string();
        }
        guard.total_size = final_size as i64;
        guard.downloaded = final_size;
        guard.status = DownloadStatus::Completed;
        guard.status_detail = String::new();
        guard.finished_at = now_ts();
    }

    EngineOutcome::Completed
}
