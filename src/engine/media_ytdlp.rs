use crate::engine::http_segmented::DEFAULT_UA;
use crate::engine::EngineOutcome;
use crate::models::{
    now_ts, sanitize_filename, Category, DownloadItem, DownloadKind, DownloadStatus, ProbeResponse,
    Segment,
};
use crate::platform::{
    find_aria2, find_ffmpeg, find_node, find_ytdlp, new_hidden_tokio_command,
};
use parking_lot::RwLock;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use url::Url;
use uuid::Uuid;

async fn next_lossy_line<R: AsyncRead + Unpin>(reader: &mut BufReader<R>, buf: &mut Vec<u8>) -> std::io::Result<Option<String>> {
    buf.clear();
    let n = reader.read_until(b'\n', buf).await?;
    if n == 0 {
        return Ok(None);
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    Ok(Some(String::from_utf8_lossy(buf).into_owned()))
}

fn append_cookie_pairs(
    lines: &mut String,
    cookies: &str,
    domain: &str,
    skip_names: &[&str],
) -> usize {
    let mut count = 0;
    for part in cookies.split(';') {
        let p = part.trim();
        if let Some((name, val)) = p.split_once('=') {
            let n = name.trim();
            if n.is_empty() || skip_names.iter().any(|k| k.eq_ignore_ascii_case(n)) {
                continue;
            }
            lines.push_str(&format!(
                "{}\tTRUE\t/\tFALSE\t2147483647\t{}\t{}\n",
                domain,
                n,
                val.trim()
            ));
            count += 1;
        }
    }
    count
}

fn write_netscape_cookiefile(body_lines: &str) -> Option<PathBuf> {
    if body_lines.trim().is_empty() {
        return None;
    }
    let mut full = String::from("# Netscape HTTP Cookie File\n");
    full.push_str(body_lines);
    let path = std::env::temp_dir().join(format!("fvd_ck_{}.txt", Uuid::new_v4().simple()));
    if std::fs::write(&path, full).is_ok() {
        Some(path)
    } else {
        None
    }
}

fn create_temp_cookiefile(cookies: &str, domain: &str) -> Option<PathBuf> {
    if cookies.trim().is_empty() {
        return None;
    }
    let mut lines = String::new();
    if append_cookie_pairs(&mut lines, cookies, domain, &[]) == 0 {
        return None;
    }
    write_netscape_cookiefile(&lines)
}

fn extract_pornhub_challenge_script(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(rel_s) = lower[search_from..].find("<script") {
        let s_idx = search_from + rel_s;
        let Some(rel_gt) = lower[s_idx..].find('>') else {
            break;
        };
        let content_start = s_idx + rel_gt + 1;
        let Some(rel_end) = lower[content_start..].find("</script>") else {
            break;
        };
        let content_end = content_start + rel_end;
        let raw = html[content_start..content_end].trim();
        if raw.contains("leastFactor") || raw.contains("RNKEY=") || raw.contains("KEY=") {
            let cleaned = raw
                .trim_start_matches("<!--")
                .trim_end_matches("//-->")
                .trim()
                .to_string();
            return Some(cleaned);
        }
        search_from = content_end + "</script>".len();
    }
    None
}

async fn prepare_media_cookiefile(
    target_url: &str,
    existing_cookies: &str,
    ua: &str,
    proxy: &str,
) -> Option<PathBuf> {
    let low = target_url.to_ascii_lowercase();
    let is_ph = low.contains("pornhub") || low.contains("phncdn");
    if !is_ph {
        return create_temp_cookiefile(existing_cookies, &domain_from_url(target_url));
    }

    let ua_val = if ua.trim().is_empty() {
        DEFAULT_UA
    } else {
        ua.trim()
    };

    let mut solved_key: Option<(String, String)> = None;
    if low.contains("pornhub") {
        if let Some(node_path) = find_node() {
            let mut builder = reqwest::Client::builder()
                .danger_accept_invalid_certs(true)
                .timeout(Duration::from_secs(12));
            if !proxy.trim().is_empty() {
                if let Ok(px) = reqwest::Proxy::all(proxy.trim()) {
                    builder = builder.proxy(px);
                }
            }
            if let Ok(client) = builder.build() {
                if let Ok(resp) = client
                    .get(target_url)
                    .header(reqwest::header::USER_AGENT, ua_val)
                    .header(
                        reqwest::header::ACCEPT,
                        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
                    )
                    .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
                    .send()
                    .await
                {
                    if let Ok(html) = resp.text().await {
                        if let Some(raw_js) = extract_pornhub_challenge_script(&html) {
                            const NODE_SOLVER: &str = r#"
const vm = require('vm');
const raw = process.env.FVD_PH_JS || '';
const ctx = {
  document: { cookie: '', location: { reload: function() {} } },
  location: { reload: function() {} },
  navigator: { userAgent: process.env.FVD_PH_UA || '' },
  setTimeout: function(fn) { if (typeof fn === 'function') { try { fn(); } catch (e) {} } },
};
ctx.window = ctx;
ctx.self = ctx;
try {
  vm.runInNewContext(raw, ctx, { timeout: 3000 });
  if (typeof ctx.go === 'function') { ctx.go(); }
} catch (e) {}
process.stdout.write(String(ctx.document.cookie || ''));
"#;
                            if let Ok(out) = new_hidden_tokio_command(node_path)
                                .args(["-e", NODE_SOLVER])
                                .env("FVD_PH_JS", &raw_js)
                                .env("FVD_PH_UA", ua_val)
                                .stdout(Stdio::piped())
                                .stderr(Stdio::null())
                                .output()
                                .await
                            {
                                let stdout = String::from_utf8_lossy(&out.stdout);
                                for seg in stdout.split(';') {
                                    let t = seg.trim();
                                    if t.starts_with("RNKEY=") || t.starts_with("KEY=") {
                                        if let Some((k, v)) = t.split_once('=') {
                                            solved_key =
                                                Some((k.trim().to_string(), v.trim().to_string()));
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if existing_cookies.trim().is_empty() && solved_key.is_none() {
        return None;
    }

    let mut lines = String::new();
    let skip: Vec<&str> = if let Some((ref k, _)) = solved_key {
        vec![
            k.as_str(),
            "age_verified",
            "accessAgeDisclaimerPH",
            "accessAgeDisclaimerUK",
            "accessPH",
        ]
    } else {
        vec![
            "age_verified",
            "accessAgeDisclaimerPH",
            "accessAgeDisclaimerUK",
            "accessPH",
        ]
    };
    append_cookie_pairs(&mut lines, existing_cookies, ".pornhub.com", &skip);
    append_cookie_pairs(
        &mut lines,
        "age_verified=1; accessAgeDisclaimerPH=1; accessAgeDisclaimerUK=1; accessPH=1",
        ".pornhub.com",
        &[],
    );
    if let Some((k, v)) = solved_key {
        lines.push_str(&format!(
            ".pornhub.com\tTRUE\t/\tFALSE\t2147483647\t{}\t{}\n",
            k, v
        ));
    }
    write_netscape_cookiefile(&lines)
}

fn domain_from_url(raw: &str) -> String {
    if let Ok(u) = Url::parse(raw) {
        if let Some(h) = u.host_str() {
            let parts: Vec<&str> = h.split('.').collect();
            if parts.len() >= 2 {
                return format!(".{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
            }
            return h.to_string();
        }
    }
    ".pornhub.com".to_string()
}

pub async fn probe_media(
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
        kind: DownloadKind::Media,
        filename: String::new(),
        title: String::new(),
        category: Category::Video,
        total_size: -1,
        resumable: true,
        duration_secs: None,
        uploader: String::new(),
        formats: vec![
            "En İyi Kalite (Oto MP4)".to_string(),
            "Full HD (1080p)".to_string(),
            "HD (720p)".to_string(),
            "SD (480p)".to_string(),
            "Sadece Ses (MP3 320kbps)".to_string(),
        ],
        error: String::new(),
    };

    let Some(ytdlp) = find_ytdlp() else {
        out.error = "yt-dlp motoru bulunamadı.".to_string();
        return out;
    };

    let solve_target = if url.to_ascii_lowercase().contains("pornhub") || referrer.is_empty() {
        url
    } else {
        referrer
    };
    let temp_ck = prepare_media_cookiefile(solve_target, cookies, ua, proxy).await;

    let mut cmd = new_hidden_tokio_command(&ytdlp);
    cmd.env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");
    cmd.args([
        "--dump-single-json",
        "--encoding",
        "utf-8",
        "--no-playlist",
        "--no-warnings",
        "--no-check-certificate",
        "--geo-bypass",
        "--socket-timeout",
        "15",
    ]);
    if let Some(ff) = find_ffmpeg() {
        cmd.arg("--ffmpeg-location").arg(ff);
    }
    if let Some(nd) = find_node() {
        cmd.arg("--js-runtimes")
            .arg(format!("node:{}", nd.to_string_lossy()));
    }
    if !proxy.trim().is_empty() {
        cmd.arg("--proxy").arg(proxy.trim());
    }
    if let Some(ref ck) = temp_ck {
        cmd.arg("--cookies").arg(ck);
    }
    let ua_val = if ua.trim().is_empty() {
        DEFAULT_UA
    } else {
        ua.trim()
    };
    cmd.arg("--user-agent").arg(ua_val);
    if !referrer.trim().is_empty() {
        cmd.arg("--referer").arg(referrer.trim());
    }
    cmd.arg(url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let res = tokio::time::timeout(Duration::from_secs(28), cmd.output()).await;
    if let Some(ref ck) = temp_ck {
        let _ = std::fs::remove_file(ck);
    }

    match res {
        Ok(Ok(output)) if output.status.success() => {
            if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
                if let Some(first) = v
                    .get("entries")
                    .and_then(|e| e.as_array())
                    .and_then(|arr| arr.first())
                    .cloned()
                {
                    v = first;
                }
                let title = v
                    .get("title")
                    .and_then(|x| x.as_str())
                    .unwrap_or("Video")
                    .to_string();
                let uploader = v
                    .get("uploader")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                let dur = v.get("duration").and_then(|x| x.as_u64());
                let size = v
                    .get("filesize")
                    .or_else(|| v.get("filesize_approx"))
                    .and_then(|x| x.as_i64())
                    .unwrap_or(-1);

                let mut heights: Vec<u64> = Vec::new();
                if let Some(fmts) = v.get("formats").and_then(|x| x.as_array()) {
                    for f in fmts {
                        if let Some(h) = f.get("height").and_then(|x| x.as_u64()) {
                            if h >= 240 && !heights.contains(&h) {
                                heights.push(h);
                            }
                        }
                    }
                }
                heights.sort_unstable_by(|a, b| b.cmp(a));
                let mut fmt_opts = vec!["En İyi Kalite (Oto MP4)".to_string()];
                for h in heights {
                    let lbl = match h {
                        2160 => "4K (2160p)".to_string(),
                        1440 => "2K (1440p)".to_string(),
                        1080 => "Full HD (1080p)".to_string(),
                        720 => "HD (720p)".to_string(),
                        480 => "SD (480p)".to_string(),
                        360 => "Düşük (360p)".to_string(),
                        other => format!("{}p", other),
                    };
                    if !fmt_opts.contains(&lbl) {
                        fmt_opts.push(lbl);
                    }
                }
                fmt_opts.push("Sadece Ses (MP3 320kbps)".to_string());
                fmt_opts.push("Sadece Ses (M4A)".to_string());

                out.ok = true;
                out.title = title.clone();
                out.filename = format!("{}.mp4", sanitize_filename(&title));
                out.uploader = uploader;
                out.duration_secs = dur;
                out.total_size = size;
                out.formats = fmt_opts;
            } else {
                out.error = "Video metadatası çözümlenemedi.".to_string();
            }
        }
        Ok(Ok(output)) => {
            let err = String::from_utf8_lossy(&output.stderr);
            let last_line = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("Video analizi başarısız.");
            out.error = last_line.trim_start_matches("ERROR:").trim().to_string();
        }
        Ok(Err(e)) => {
            out.error = format!("yt-dlp başlatılamadı: {}", e);
        }
        Err(_) => {
            out.error = "Video analizi zaman aşımına uğradı.".to_string();
        }
    }

    out
}

fn quality_args(url: &str, quality: &str) -> (String, Option<&'static str>, Vec<&'static str>) {
    let low = url.to_ascii_lowercase();
    let is_direct =
        low.contains(".m3u8") || low.contains(".mpd") || low.contains("phncdn.com/videos/");
    if is_direct {
        return ("best".to_string(), Some("mp4"), Vec::new());
    }
    if quality.contains("MP3") {
        return (
            "ba/b".to_string(),
            None,
            vec!["-x", "--audio-format", "mp3", "--audio-quality", "320K"],
        );
    }
    if quality.contains("M4A") {
        return ("ba[ext=m4a]/ba/b".to_string(), None, vec!["-x", "--audio-format", "m4a"]);
    }
    if quality.contains("4K") || quality.contains("2160") {
        return (
            "bv*[height<=2160]+ba/b[height<=2160]/b/best".to_string(),
            Some("mp4"),
            Vec::new(),
        );
    }
    if quality.contains("2K") || quality.contains("1440") {
        return (
            "bv*[height<=1440]+ba/b[height<=1440]/b/best".to_string(),
            Some("mp4"),
            Vec::new(),
        );
    }
    if quality.contains("1080") || quality.contains("Full HD") {
        return (
            "bv*[height<=1080]+ba/b[height<=1080]/b/best".to_string(),
            Some("mp4"),
            Vec::new(),
        );
    }
    if quality.contains("720") || quality.contains("HD") {
        return (
            "bv*[height<=720]+ba/b[height<=720]/b/best".to_string(),
            Some("mp4"),
            Vec::new(),
        );
    }
    if quality.contains("480") {
        return (
            "bv*[height<=480]+ba/b[height<=480]/b/best".to_string(),
            Some("mp4"),
            Vec::new(),
        );
    }
    if quality.contains("360") {
        return (
            "bv*[height<=360]+ba/b[height<=360]/b/best".to_string(),
            Some("mp4"),
            Vec::new(),
        );
    }
    // Generic custom resolution like "1080p" or "540p"
    if let Some(num) = quality
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse::<u32>().ok())
    {
        if num >= 144 {
            return (
                format!("bv*[height<={n}]+ba/b[height<={n}]/b/best", n = num),
                Some("mp4"),
                Vec::new(),
            );
        }
    }
    ("bv*+ba/b/best".to_string(), Some("mp4"), Vec::new())
}

pub async fn run_media_download(
    item_lock: Arc<RwLock<DownloadItem>>,
    stop_flag: Arc<AtomicBool>,
    global_speed_kbps: Arc<AtomicU64>,
    proxy: String,
    use_aria2: bool,
    cookie_browser: String,
    on_tick: Arc<dyn Fn() + Send + Sync>,
) -> EngineOutcome {
    let Some(ytdlp_path) = find_ytdlp() else {
        return EngineOutcome::Error(
            "yt-dlp.exe bulunamadı! Ayarlar'dan yt-dlp motorunu kontrol edin.".to_string(),
        );
    };

    let snap = {
        let mut g = item_lock.write();
        g.status_detail = "Video analiz ediliyor...".to_string();
        g.resumable = true;
        let _ = std::fs::create_dir_all(&g.save_dir);
        g.clone()
    };
    on_tick();

    let primary_url = if !snap.stream_url.trim().is_empty() {
        snap.stream_url.trim().to_string()
    } else {
        snap.url.clone()
    };

    let mut urls_to_try = vec![primary_url.clone()];
    if !snap.stream_url.trim().is_empty() && snap.url != snap.stream_url.trim() {
        urls_to_try.push(snap.url.clone());
    }

    let ref_url = if !snap.referrer.trim().is_empty() {
        snap.referrer.clone()
    } else if !snap.page_url.trim().is_empty() {
        snap.page_url.clone()
    } else {
        snap.url.clone()
    };

    let check_target = if !snap.page_url.is_empty() {
        &snap.page_url
    } else if !snap.referrer.is_empty() && snap.referrer.to_ascii_lowercase().contains("pornhub") {
        &snap.referrer
    } else {
        &snap.url
    };
    let mut temp_cookiefile =
        prepare_media_cookiefile(check_target, &snap.cookies, &snap.user_agent, &proxy).await;

    let low_check = format!("{} {}", check_target, snap.url).to_ascii_lowercase();
    let is_adult_site = ["pornhub", "phncdn", "redtube", "youporn"]
        .iter()
        .any(|d| low_check.contains(d));

    // Build attempt list: (url, apply_duration_filter)
    let mut attempts: Vec<(String, bool)> = urls_to_try
        .iter()
        .map(|u| (u.clone(), is_adult_site))
        .collect();
    if is_adult_site {
        if let Some(last_u) = urls_to_try.last() {
            // Final fallback without duration filter in case the user is downloading a short (<45s) clip
            attempts.push((last_u.clone(), false));
        }
    }

    let mut last_error = String::new();
    let mut final_file_detected: Option<PathBuf> = None;

    for (idx_try, (try_url, apply_dur_filter)) in attempts.iter().enumerate() {
        if stop_flag.load(Ordering::Relaxed) {
            if let Some(ref ck) = temp_cookiefile {
                let _ = std::fs::remove_file(ck);
            }
            return EngineOutcome::Paused;
        }

        // If falling back from stream_url to page_url, make sure Pornhub cookie is solved if needed
        if idx_try > 0 && temp_cookiefile.is_none() {
            temp_cookiefile =
                prepare_media_cookiefile(try_url, &snap.cookies, &snap.user_agent, &proxy).await;
        }

        let (fmt_spec, merge_fmt, post_args) = quality_args(try_url, &snap.quality);
        let outtmpl = if !snap.filename.trim().is_empty() {
            let stem = Path::new(&snap.filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            let safe_stem = sanitize_filename(stem);
            Path::new(&snap.save_dir)
                .join(format!("{}.%(ext)s", safe_stem))
                .to_string_lossy()
                .to_string()
        } else if !snap.title.trim().is_empty() {
            let safe_t = sanitize_filename(&snap.title);
            Path::new(&snap.save_dir)
                .join(format!("{}.%(ext)s", safe_t))
                .to_string_lossy()
                .to_string()
        } else {
            Path::new(&snap.save_dir)
                .join("%(title).150B [%(id)s].%(ext)s")
                .to_string_lossy()
                .to_string()
        };

        let conns = snap.connections.clamp(1, 16);
        let mut cmd = new_hidden_tokio_command(&ytdlp_path);
        cmd.env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8");
        cmd.args([
            "-f",
            &fmt_spec,
            "-o",
            &outtmpl,
            "--encoding",
            "utf-8",
            "--no-playlist",
            "--no-simulate",
            "--progress",
            "--continue",
            "--no-warnings",
            "--no-check-certificate",
            "--geo-bypass",
            "--newline",
            "--retries",
            "10",
            "--fragment-retries",
            "10",
            "--concurrent-fragments",
            &conns.to_string(),
            "--progress-template",
            "download:FVDPROG|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(progress.fragment_index)s|%(progress.fragment_count)s",
            "--print",
            "before_dl:FVDTITLE|%(title)s",
            "--print",
            "after_move:FVDFINAL|%(filepath)s",
        ]);

        if let Some(mf) = merge_fmt {
            cmd.args(["--merge-output-format", mf]);
        }
        for pa in post_args {
            cmd.arg(pa);
        }
        if let Some(ff) = find_ffmpeg() {
            cmd.arg("--ffmpeg-location").arg(ff);
        }
        if let Some(nd) = find_node() {
            cmd.arg("--js-runtimes")
                .arg(format!("node:{}", nd.to_string_lossy()));
        }
        if use_aria2 {
            if let Some(a2) = find_aria2() {
                if let Some(parent) = a2.parent() {
                    let cur_path = std::env::var_os("PATH").unwrap_or_default();
                    let mut paths = vec![parent.to_path_buf()];
                    paths.extend(std::env::split_paths(&cur_path));
                    if let Ok(joined) = std::env::join_paths(paths) {
                        cmd.env("PATH", joined);
                    }
                }
                cmd.args(["--downloader", "aria2c"]);
            }
        }
        let g_lim = global_speed_kbps.load(Ordering::Relaxed);
        let eff_lim = match (snap.speed_limit_kbps, g_lim) {
            (0, 0) => 0,
            (a, 0) => a,
            (0, b) => b,
            (a, b) => a.min(b),
        };
        if eff_lim > 0 {
            cmd.args(["--limit-rate", &format!("{}K", eff_lim)]);
        }

        if !proxy.trim().is_empty() {
            cmd.arg("--proxy").arg(proxy.trim());
        }
        if let Some(ref ck) = temp_cookiefile {
            cmd.arg("--cookies").arg(ck);
        } else if !cookie_browser.trim().is_empty() && cookie_browser != "Kapalı" {
            let b = if cookie_browser == "Otomatik" {
                "chrome".to_string()
            } else {
                cookie_browser.to_ascii_lowercase()
            };
            cmd.arg("--cookies-from-browser").arg(b);
        }

        let ua_val = if snap.user_agent.trim().is_empty() {
            DEFAULT_UA
        } else {
            snap.user_agent.trim()
        };
        cmd.arg("--user-agent").arg(ua_val);
        if !ref_url.trim().is_empty() {
            cmd.arg("--referer").arg(ref_url.trim());
        }

        if *apply_dur_filter {
            cmd.args(["--match-filter", "duration >=? 45"]);
        }

        cmd.arg(try_url);
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                last_error = format!("yt-dlp başlatılamadı: {}", e);
                continue;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let err_buf = Arc::new(parking_lot::Mutex::new(Vec::<String>::new()));
        let filter_skipped = Arc::new(AtomicBool::new(false));

        if let Some(se) = stderr {
            let err_c = err_buf.clone();
            let filt_c = filter_skipped.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(se);
                let mut buf = Vec::with_capacity(512);
                while let Ok(Some(line)) = next_lossy_line(&mut reader, &mut buf).await {
                    if line.contains("does not pass filter") {
                        filt_c.store(true, Ordering::Relaxed);
                    }
                    let mut g = err_c.lock();
                    g.push(line);
                    if g.len() > 25 {
                        g.remove(0);
                    }
                }
            });
        }

        let mut last_tick = Instant::now();
        let mut paused = false;

        if let Some(so) = stdout {
            let mut reader = BufReader::new(so);
            let mut line_buf = Vec::with_capacity(512);
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(120)) => {
                        if stop_flag.load(Ordering::Relaxed) {
                            paused = true;
                            let _ = child.kill().await;
                            break;
                        }
                    }
                    line_res = next_lossy_line(&mut reader, &mut line_buf) => {
                        if stop_flag.load(Ordering::Relaxed) {
                            paused = true;
                            let _ = child.kill().await;
                            break;
                        }
                        match line_res {
                            Ok(Some(line)) => {
                                if line.contains("does not pass filter") {
                                    filter_skipped.store(true, Ordering::Relaxed);
                                }
                                if let Some(rest) = line.strip_prefix("FVDPROG|") {
                                    let parts: Vec<&str> = rest.split('|').collect();
                                    if parts.len() >= 5 {
                                        let dl = parts[0].trim().parse::<f64>().unwrap_or(0.0).max(0.0) as u64;
                                        let tot_exact = parts[1].trim().parse::<f64>().ok().map(|v| v as i64).unwrap_or(-1);
                                        let tot_est = parts[2].trim().parse::<f64>().ok().map(|v| v as i64).unwrap_or(-1);
                                        let frag_idx = parts.get(5).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0);
                                        let frag_cnt = parts.get(6).and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0);
                                        let mut tot = if tot_exact > 0 { tot_exact } else { tot_est };
                                        if tot <= 0 && frag_cnt > 0.0 && frag_idx > 0.0 && dl > 0 {
                                            tot = ((dl as f64 / frag_idx) * frag_cnt) as i64;
                                        }
                                        let spd = parts[3].trim().parse::<f64>().unwrap_or(0.0).max(0.0);
                                        let eta = parts[4].trim().parse::<f64>().unwrap_or(0.0).max(0.0);

                                        {
                                            let mut g = item_lock.write();
                                            if tot > 0 {
                                                g.total_size = tot;
                                            }
                                            g.downloaded = dl;
                                            g.speed_bps = spd;
                                            g.eta_secs = eta;
                                            g.active_connections = conns;
                                            g.status_detail = String::new();
                                            if g.total_size > 0 {
                                                let total_u = g.total_size as u64;
                                                let n = conns as u64;
                                                let seg_len = (total_u / n).max(1);
                                                let mut segs = Vec::with_capacity(n as usize);
                                                let mut rem_dl = dl;
                                                for i in 0..n {
                                                    let s_start = i * seg_len;
                                                    let s_end = if i == n - 1 { total_u - 1 } else { (i + 1) * seg_len - 1 };
                                                    let cap = s_end.saturating_sub(s_start) + 1;
                                                    let filled = rem_dl.min(cap);
                                                    rem_dl = rem_dl.saturating_sub(filled);
                                                    segs.push(Segment { start: s_start, end: s_end, downloaded: filled });
                                                }
                                                g.segments = segs;
                                            }
                                        }
                                        if last_tick.elapsed() >= Duration::from_millis(250) {
                                            last_tick = Instant::now();
                                            on_tick();
                                        }
                                    }
                                } else if let Some(raw_title) = line.strip_prefix("FVDTITLE|") {
                                    let t = raw_title.trim();
                                    if !t.is_empty() && t != "NA" {
                                        let mut g = item_lock.write();
                                        if g.title.is_empty() {
                                            g.title = t.to_string();
                                        }
                                        on_tick();
                                    }
                                } else if let Some(fp) = line.strip_prefix("FVDFINAL|") {
                                    let p = PathBuf::from(fp.trim());
                                    if p.is_file() {
                                        final_file_detected = Some(p);
                                    }
                                } else if line.contains("[Merger]") || line.contains("[ExtractAudio]") {
                                    item_lock.write().status_detail = "FFmpeg ile işleniyor...".to_string();
                                    on_tick();
                                }
                            }
                            Ok(None) => break,
                            Err(_) => break,
                        }
                    }
                }
            }
        }

        if paused || stop_flag.load(Ordering::Relaxed) {
            let _ = child.kill().await;
            let _ = child.wait().await;
            let mut g = item_lock.write();
            g.speed_bps = 0.0;
            g.eta_secs = 0.0;
            g.active_connections = 0;
            g.status_detail = String::new();
            if let Some(ref ck) = temp_cookiefile {
                let _ = std::fs::remove_file(ck);
            }
            return EngineOutcome::Paused;
        }

        let status = child.wait().await;
        if let Ok(st) = status {
            if st.success() {
                if *apply_dur_filter
                    && filter_skipped.load(Ordering::Relaxed)
                    && final_file_detected.is_none()
                    && idx_try + 1 < attempts.len()
                {
                    // Short ad stream or clip skipped by duration filter; try fallback URL or unfiltered retry
                    continue;
                }
                last_error.clear();
                break;
            }
        }
        let errs = err_buf.lock();
        let err_line = errs
            .iter()
            .rev()
            .find(|l| l.contains("ERROR:") || !l.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "Medya indirme başarısız oldu.".to_string());
        last_error = err_line.trim_start_matches("ERROR:").trim().to_string();
    }

    if let Some(ref ck) = temp_cookiefile {
        let _ = std::fs::remove_file(ck);
    }

    if !last_error.is_empty() {
        let mut g = item_lock.write();
        g.speed_bps = 0.0;
        g.eta_secs = 0.0;
        g.active_connections = 0;
        g.status_detail = String::new();
        return EngineOutcome::Error(last_error.chars().take(180).collect());
    }

    {
        let mut g = item_lock.write();
        if let Some(ref fp) = final_file_detected {
            if let Some(name) = fp.file_name().and_then(|n| n.to_str()) {
                g.filename = name.to_string();
            }
            if let Ok(meta) = std::fs::metadata(fp) {
                g.total_size = meta.len() as i64;
                g.downloaded = meta.len();
            }
        } else if let Some(fp) = g.file_path() {
            if let Ok(meta) = std::fs::metadata(&fp) {
                g.total_size = meta.len() as i64;
                g.downloaded = meta.len();
            }
        }
        if g.filename.is_empty() && !g.title.is_empty() {
            let ext = if g.quality.contains("MP3") {
                "mp3"
            } else if g.quality.contains("M4A") {
                "m4a"
            } else {
                "mp4"
            };
            g.filename = format!("{}.{}", sanitize_filename(&g.title), ext);
        }
        g.category = if g.quality.contains("MP3") || g.quality.contains("M4A") {
            Category::Music
        } else {
            let c = Category::from_filename(&g.filename);
            if c == Category::Other {
                Category::Video
            } else {
                c
            }
        };
        g.status = DownloadStatus::Completed;
        g.status_detail = String::new();
        g.speed_bps = 0.0;
        g.eta_secs = 0.0;
        g.active_connections = 0;
        g.finished_at = now_ts();
    }

    EngineOutcome::Completed
}
