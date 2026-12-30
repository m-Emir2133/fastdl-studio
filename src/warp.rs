use crate::models::AppSettings;
use crate::platform::new_hidden_tokio_command;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WarpStatus {
    pub installed: bool,
    pub connected: bool,
    pub status_raw: String,
    pub daemon_mode: String,
    pub warp_enabled: bool,
    pub warp_mode: String,
    pub proxy_port: u16,
    pub effective_proxy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WarpVerifyResult {
    pub ok: bool,
    pub warp_active: bool,
    pub warp_tier: String,
    pub masked_ip: String,
    pub colo: String,
    pub dns_hidden: bool,
    pub error: String,
}

pub fn find_warp_cli() -> Option<PathBuf> {
    let default_win = PathBuf::from(r"C:\Program Files\Cloudflare\Cloudflare WARP\warp-cli.exe");
    if default_win.is_file() {
        return Some(default_win);
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join("warp-cli.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

async fn run_warp_cmd(cli: &PathBuf, args: &[&str]) -> Result<String, String> {
    let mut cmd = new_hidden_tokio_command(cli);
    cmd.arg("--no-ansi");
    cmd.args(args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let out = tokio::time::timeout(Duration::from_secs(10), cmd.output())
        .await
        .map_err(|_| "warp-cli komutu zaman aşımına uğradı.".to_string())?
        .map_err(|e| format!("warp-cli çalıştırılamadı: {}", e))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let msg = if !stderr.trim().is_empty() {
            stderr
        } else {
            stdout
        };
        Err(msg.trim().to_string())
    }
}

pub async fn query_warp_status(settings: &AppSettings) -> WarpStatus {
    let port = if settings.warp_proxy_port == 0 {
        40000
    } else {
        settings.warp_proxy_port
    };
    let mut ws = WarpStatus {
        installed: false,
        connected: false,
        status_raw: "Disconnected".to_string(),
        daemon_mode: String::new(),
        warp_enabled: settings.warp_enabled,
        warp_mode: settings.warp_mode.clone(),
        proxy_port: port,
        effective_proxy: String::new(),
    };

    let Some(cli) = find_warp_cli() else {
        ws.status_raw = "Kurulu Değil".to_string();
        return ws;
    };
    ws.installed = true;

    if let Ok(st_out) = run_warp_cmd(&cli, &["status"]).await {
        let mut reason = String::new();
        for line in st_out.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Status update:") {
                ws.status_raw = rest.trim().to_string();
                ws.connected = ws.status_raw.eq_ignore_ascii_case("Connected");
            } else if let Some(r) = trimmed.strip_prefix("Reason:") {
                reason = r.trim().to_string();
            }
        }
        if !ws.connected && !reason.is_empty() && ws.status_raw != "Disconnected" {
            ws.status_raw = format!("{} ({})", ws.status_raw, reason);
        }
    }

    if let Ok(cfg_out) = run_warp_cmd(&cli, &["settings"]).await {
        for line in cfg_out.lines() {
            if let Some(idx) = line.find("Mode:") {
                ws.daemon_mode = line[idx + 5..].trim().to_string();
                break;
            }
        }
    }

    let daemon_is_proxy = ws.daemon_mode.to_ascii_lowercase().contains("proxy");
    if ws.connected && daemon_is_proxy {
        ws.effective_proxy = format!("socks5h://127.0.0.1:{}", port);
    }
    ws
}

async fn wait_for_warp_connected(
    cli: &PathBuf,
    max_wait: Duration,
    break_on_unable_after: Option<Duration>,
) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed() < max_wait {
        tokio::time::sleep(Duration::from_millis(400)).await;
        if let Ok(out) = run_warp_cmd(cli, &["status"]).await {
            for line in out.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("Status update:") {
                    let status = rest.trim();
                    if status.eq_ignore_ascii_case("Connected") {
                        return true;
                    }
                    if status.starts_with("Unable") {
                        if let Some(limit) = break_on_unable_after {
                            if start.elapsed() >= limit {
                                return false;
                            }
                        }
                    }
                }
            }
        }
    }
    false
}

pub async fn toggle_warp(
    enable: bool,
    mode: &str,
    port: u16,
    settings_snapshot: &AppSettings,
) -> Result<WarpStatus, String> {
    let Some(cli) = find_warp_cli() else {
        return Err("Cloudflare WARP bu bilgisayarda bulunamadı.".to_string());
    };
    let port = if port == 0 { 40000 } else { port };

    if !enable {
        let _ = run_warp_cmd(&cli, &["--accept-tos", "disconnect"]).await;
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let st = query_warp_status(settings_snapshot).await;
            if !st.connected {
                return Ok(st);
            }
        }
        return Ok(query_warp_status(settings_snapshot).await);
    }

    // Preserve default MASQUE PMTUD behavior (pmtu=1300) by clearing protocol overrides upfront
    let _ = run_warp_cmd(&cli, &["--accept-tos", "tunnel", "protocol", "reset"]).await;
    let _ = run_warp_cmd(&cli, &["--accept-tos", "tunnel", "masque-options", "reset"]).await;

    if mode == "proxy" {
        run_warp_cmd(&cli, &["--accept-tos", "mode", "proxy"]).await?;
        let port_str = port.to_string();
        run_warp_cmd(&cli, &["--accept-tos", "proxy", "port", &port_str]).await?;
        run_warp_cmd(&cli, &["--accept-tos", "connect"]).await?;

        if wait_for_warp_connected(&cli, Duration::from_secs(8), Some(Duration::from_secs(4))).await {
            let st = query_warp_status(settings_snapshot).await;
            if st.connected {
                return Ok(st);
            }
        }
        let _ = run_warp_cmd(&cli, &["--accept-tos", "disconnect"]).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    run_warp_cmd(&cli, &["--accept-tos", "mode", "warp+doh"]).await?;
    run_warp_cmd(&cli, &["--accept-tos", "connect"]).await?;

    if wait_for_warp_connected(&cli, Duration::from_secs(20), None).await {
        let mut st = query_warp_status(settings_snapshot).await;
        if st.connected {
            st.warp_mode = "warp_doh".to_string();
            return Ok(st);
        }
    }

    // Automatic Encrypted DNS (DoH 1.1.1.1) fallback when full tunnel UDP/MASQUE is blocked on Wi-Fi
    let _ = run_warp_cmd(&cli, &["--accept-tos", "disconnect"]).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    run_warp_cmd(&cli, &["--accept-tos", "mode", "doh"]).await?;
    run_warp_cmd(&cli, &["--accept-tos", "connect"]).await?;

    let _ = wait_for_warp_connected(&cli, Duration::from_secs(6), None).await;
    let st = query_warp_status(settings_snapshot).await;
    if st.connected {
        return Ok(st);
    }

    let _ = run_warp_cmd(&cli, &["--accept-tos", "disconnect"]).await;
    Err(format!(
        "Cloudflare WARP bağlantısı kurulamadı: {}",
        st.status_raw
    ))
}

pub async fn ensure_warp_connected(settings: &AppSettings) -> Result<(), String> {
    let cur = query_warp_status(settings).await;
    if !cur.installed {
        return Err("Cloudflare WARP kurulu değil.".to_string());
    }
    if cur.connected {
        return Ok(());
    }
    let port = if settings.warp_proxy_port == 0 {
        40000
    } else {
        settings.warp_proxy_port
    };
    let res = toggle_warp(true, &settings.warp_mode, port, settings).await?;
    if res.connected {
        Ok(())
    } else {
        Err(format!("WARP bağlanamadı ({})", res.status_raw))
    }
}

pub async fn verify_warp_connection(proxy_url: &str, ws: &WarpStatus) -> WarpVerifyResult {
    let mut out = WarpVerifyResult::default();

    let mut builder = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(10));
    if !proxy_url.trim().is_empty() {
        match reqwest::Proxy::all(proxy_url.trim()) {
            Ok(px) => {
                builder = builder.proxy(px);
            }
            Err(e) => {
                out.error = format!("Proxy ayarlanamadı: {}", e);
                return out;
            }
        }
    }

    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            out.error = format!("İstemci hatası: {}", e);
            return out;
        }
    };

    let body = match client.get("https://cloudflare.com/cdn-cgi/trace").send().await {
        Ok(r) => match r.text().await {
            Ok(t) => t,
            Err(e) => {
                out.error = format!("Yanıt okunamadı: {}", e);
                return out;
            }
        },
        Err(e) => {
            out.error = format!("Bağlantı testi başarısız: {}", e);
            return out;
        }
    };

    let mut ip_raw = String::new();
    let mut warp_val = String::new();
    let mut colo = String::new();
    for line in body.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "ip" => ip_raw = v.trim().to_string(),
                "warp" => warp_val = v.trim().to_string(),
                "colo" => colo = v.trim().to_string(),
                _ => {}
            }
        }
    }

    out.ok = true;
    out.warp_tier = warp_val.clone();
    out.warp_active = warp_val == "on" || warp_val == "plus";
    let doh_only = ws.connected && ws.daemon_mode.eq_ignore_ascii_case("DnsOverHttps");
    out.dns_hidden = out.warp_active || doh_only;
    if doh_only && !out.warp_active {
        out.warp_tier = "doh (1.1.1.1)".to_string();
    }
    out.colo = colo;
    out.masked_ip = mask_ip(&ip_raw);
    out
}

fn mask_ip(ip: &str) -> String {
    let parts: Vec<&str> = ip.split('.').collect();
    if parts.len() == 4 {
        return format!("{}.{}.*.*", parts[0], parts[1]);
    }
    if let Some((head, _)) = ip.split_once(':') {
        return format!("{}::***", head);
    }
    ip.to_string()
}
