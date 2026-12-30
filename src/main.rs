#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod manager;
mod models;
mod platform;
mod server;
mod storage;
mod warp;

use crate::manager::DownloadManager;
use crate::models::{AddDownloadRequest, APP_VERSION};
use crate::platform::{
    current_desktop_name, data_dir, open_path_shell, register_url_protocol, webview_profile_dir,
};
use crate::server::{build_router, AppState, DEFAULT_PORT};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon as WindowIcon, Theme, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon as TrayIconImg, MouseButton, TrayIconBuilder, TrayIconEvent};
use url::Url;
use wry::{WebContext, WebViewBuilder};

const EMBEDDED_ICON: &[u8] = include_bytes!("../assets/app_icon.png");

#[derive(Debug, Clone)]
enum UserEvent {
    RestoreWindow,
    TrayMenu(MenuId),
    QuitApp,
}

#[derive(Default)]
struct CliIntent {
    background: bool,
    headless_smoke: bool,
    action: String,
    protocol_url: String,
    protocol_quality: String,
    protocol_open: bool,
    protocol_auto_exit: bool,
    port: u16,
}

fn parse_cli_args() -> CliIntent {
    let mut intent = CliIntent {
        port: DEFAULT_PORT,
        protocol_quality: "En İyi Kalite (Oto MP4)".to_string(),
        ..Default::default()
    };

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--background" | "--minimized" => intent.background = true,
            "--headless-smoke" => intent.headless_smoke = true,
            "--port" if i + 1 < args.len() => {
                if let Ok(p) = args[i + 1].parse::<u16>() {
                    intent.port = p;
                }
                i += 1;
            }
            _ if arg.starts_with("fastdl://") => {
                if let Ok(parsed) = Url::parse(arg) {
                    let act = parsed
                        .host_str()
                        .unwrap_or_else(|| parsed.path().trim_matches('/'))
                        .to_string();
                    intent.action = act.clone();
                    for (k, v) in parsed.query_pairs() {
                        match k.as_ref() {
                            "url" => intent.protocol_url = v.into_owned(),
                            "quality" => intent.protocol_quality = v.into_owned(),
                            "open" => intent.protocol_open = matches!(v.as_ref(), "1" | "true" | "True"),
                            "auto_exit" => {
                                intent.protocol_auto_exit = matches!(v.as_ref(), "1" | "true" | "True")
                            }
                            _ => {}
                        }
                    }
                    if act == "open" {
                        intent.protocol_open = true;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    intent
}

fn local_http_request(
    port: u16,
    method: &str,
    path: &str,
    json_body: Option<&str>,
) -> Option<(u16, String)> {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};

    let addr: SocketAddr = format!("127.0.0.1:{}", port).parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(500)).ok()?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(700)));

    let body = json_body.unwrap_or("");
    let req = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        method,
        path,
        port,
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    if raw.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, resp_body) = match text.split_once("\r\n\r\n") {
        Some((h, b)) => (h, b.to_string()),
        None => (text.as_str(), String::new()),
    };
    let code = head.split_whitespace().nth(1)?.parse::<u16>().ok()?;
    Some((code, resp_body))
}

/// Handles single-instance delegation when an existing FastDL Studio instance is already bound on `port`.
/// Returns `true` if this secondary process handled its command and should exit.
fn try_forward_to_running_instance(intent: &CliIntent) -> bool {
    if intent.headless_smoke {
        return false;
    }

    let status_res = local_http_request(intent.port, "GET", "/api/status", None);
    let (status_ok, status_body) = match status_res {
        Some((code, body)) if (200..300).contains(&code) => (true, body),
        _ => (false, String::new()),
    };

    if intent.action == "stop" {
        if status_ok {
            let _ = local_http_request(intent.port, "POST", "/api/stop", Some("{}"));
        }
        return true;
    }

    if intent.action == "folder" {
        if status_ok {
            let _ = local_http_request(intent.port, "POST", "/api/folder", Some("{}"));
            return true;
        }
        let dir = crate::storage::load_settings().download_dir;
        let _ = open_path_shell(&dir);
        return true;
    }

    if !status_ok {
        return false;
    }

    // If an instance is running on a different Windows Desktop (e.g. an isolated sandbox desktop),
    // ask it to stop so this launch on the user's real Desktop takes over port 48123 cleanly.
    let local_desktop = current_desktop_name();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&status_body) {
        let remote_desktop = v.get("desktop").and_then(|d| d.as_str()).unwrap_or("");
        if !remote_desktop.is_empty()
            && !local_desktop.is_empty()
            && remote_desktop != local_desktop
        {
            let _ = local_http_request(intent.port, "POST", "/api/stop", Some("{}"));
            for _ in 0..15 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if local_http_request(intent.port, "GET", "/api/status", None).is_none() {
                    break;
                }
            }
            return false;
        }
    }

    if intent.action == "start" {
        return true;
    }

    if !intent.protocol_url.is_empty() {
        let body = serde_json::json!({
            "url": intent.protocol_url,
            "quality": intent.protocol_quality,
            "auto_start": true,
            "open_window": intent.protocol_open,
            "source": "protocol"
        })
        .to_string();
        let _ = local_http_request(intent.port, "POST", "/api/add", Some(&body));
        return true;
    }

    // Plain second launch or `fastdl://open`: bring existing window to front
    if !intent.background {
        let _ = local_http_request(intent.port, "POST", "/api/open", Some("{}"));
    }
    true
}

fn load_decoded_icon() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(EMBEDDED_ICON).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let log_path = data_dir().join("error.log");
        let msg = format!("{}\n", info);
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, msg.as_bytes()));
    }));

    let intent = parse_cli_args();

    // Register fastdl:// URL protocol on startup
    let _ = register_url_protocol();

    if try_forward_to_running_instance(&intent) {
        return;
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Tokio runtime failed to initialize");

    let manager = DownloadManager::new(rt.handle().clone());

    if !intent.protocol_url.is_empty() {
        manager.add_downloads(AddDownloadRequest {
            urls: vec![intent.protocol_url.clone()],
            url: intent.protocol_url.clone(),
            filename: String::new(),
            save_dir: String::new(),
            use_category_subfolder: None,
            category: String::new(),
            kind: String::new(),
            quality: intent.protocol_quality.clone(),
            connections: None,
            speed_limit_kbps: None,
            start_mode: "now".to_string(),
            referrer: String::new(),
            page_url: String::new(),
            cookies: String::new(),
            user_agent: String::new(),
            title: String::new(),
            stream_url: String::new(),
            file_size: -1,
            source: "protocol".to_string(),
            mime: String::new(),
            use_warp: None,
        });
    }

    // Headless smoke mode: runs HTTP server + DownloadManager cleanly until /api/stop or SIGINT
    if intent.headless_smoke {
        let stop_notify = Arc::new(tokio::sync::Notify::new());
        let stop_n2 = stop_notify.clone();
        let mgr_stop = manager.clone();
        let state = AppState {
            manager: manager.clone(),
            on_stop_app: Arc::new(move || {
                mgr_stop.shutdown();
                stop_n2.notify_one();
            }),
        };
        let port = intent.port;
        rt.block_on(async move {
            let app = build_router(state);
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
                .await
                .expect("Failed to bind port");
            println!("HEADLESS_READY http://127.0.0.1:{}", port);
            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    stop_notify.notified().await;
                })
                .await
                .ok();
        });
        return;
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let proxy_restore = proxy.clone();
    let proxy_stop = proxy.clone();
    manager.set_ui_hooks(
        Arc::new(move || {
            let _ = proxy_restore.send_event(UserEvent::RestoreWindow);
        }),
        Arc::new(|_title, _body| {
            // Notifications are surfaced inside the WebView toast / tray status cleanly
        }),
    );

    let state = AppState {
        manager: manager.clone(),
        on_stop_app: Arc::new(move || {
            let _ = proxy_stop.send_event(UserEvent::QuitApp);
        }),
    };

    // Start Axum HTTP bridge + embedded UI server
    let server_ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ready_flag = server_ready.clone();
    let port = intent.port;
    rt.spawn(async move {
        let app = build_router(state);
        match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                ready_flag.store(true, Ordering::Release);
                let _ = axum::serve(listener, app).await;
            }
            Err(e) => {
                eprintln!("[Server] 127.0.0.1:{} bağlanamadı: {}", port, e);
                ready_flag.store(true, Ordering::Release);
            }
        }
    });

    // Wait briefly so WebView loads immediately with zero connection-refused flicker
    let wait_start = std::time::Instant::now();
    while !server_ready.load(Ordering::Acquire)
        && wait_start.elapsed() < std::time::Duration::from_secs(2)
    {
        std::thread::sleep(std::time::Duration::from_millis(15));
    }

    let icon_rgba = load_decoded_icon();

    let start_hidden = intent.background
        || intent.action == "start"
        || (!intent.protocol_url.is_empty() && !intent.protocol_open);

    let mut wb = WindowBuilder::new()
        .with_title(format!(
            "FastDL Studio v{} — Rust İndirme Yöneticisi",
            APP_VERSION
        ))
        .with_inner_size(LogicalSize::new(1240.0, 780.0))
        .with_min_inner_size(LogicalSize::new(980.0, 620.0))
        .with_theme(Some(Theme::Dark))
        .with_visible(!start_hidden);

    if let Some((ref rgba, w, h)) = icon_rgba {
        if let Ok(win_ico) = WindowIcon::from_rgba(rgba.clone(), w, h) {
            wb = wb.with_window_icon(Some(win_ico));
        }
    }

    let window = match wb.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            let _ = std::fs::write(data_dir().join("error.log"), format!("Window build error: {}\n", e));
            panic!("Pencere oluşturulamadı: {}", e);
        }
    };
    if !start_hidden {
        window.set_visible(false);
        window.set_visible(true);
        window.set_focus();
    }

    let web_profile = webview_profile_dir();
    let mut web_context = WebContext::new(Some(web_profile));

    let webview = match WebViewBuilder::with_web_context(&mut web_context)
        .with_url(format!("http://127.0.0.1:{}/", port))
        .with_devtools(cfg!(debug_assertions))
        .build(&window)
    {
        Ok(wv) => wv,
        Err(e) => {
            let _ = std::fs::write(data_dir().join("error.log"), format!("WebView2 build error: {}\n", e));
            panic!("WebView2 başlatılamadı: {}", e);
        }
    };

    // System Tray setup
    let tray_menu = Menu::new();
    let item_open = MenuItem::new("📥 FastDL Studio'yu Aç", true, None);
    let item_start_q = MenuItem::new("▶ İndirme Sırasını Başlat", true, None);
    let item_pause_all = MenuItem::new("⏸ Tümünü Duraklat", true, None);
    let item_folder = MenuItem::new("📂 İndirilenler Klasörü", true, None);
    let item_quit = MenuItem::new("🚪 Tamamen Çıkış", true, None);

    let id_open = item_open.id().clone();
    let id_start_q = item_start_q.id().clone();
    let id_pause_all = item_pause_all.id().clone();
    let id_folder = item_folder.id().clone();
    let id_quit = item_quit.id().clone();

    let _ = tray_menu.append_items(&[
        &item_open,
        &item_start_q,
        &item_pause_all,
        &item_folder,
        &PredefinedMenuItem::separator(),
        &item_quit,
    ]);

    let mut tray_builder = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip(format!("FastDL Studio v{} (Arka Planda Aktif)", APP_VERSION));

    if let Some((ref rgba, w, h)) = icon_rgba {
        if let Ok(t_ico) = TrayIconImg::from_rgba(rgba.clone(), w, h) {
            tray_builder = tray_builder.with_icon(t_ico);
        }
    }
    let _tray_icon = tray_builder.build().ok();

    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let _ = menu_proxy.send_event(UserEvent::TrayMenu(event.id));
    }));

    let click_proxy = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        }
        | TrayIconEvent::Click {
            button: MouseButton::Left,
            ..
        } = event
        {
            let _ = click_proxy.send_event(UserEvent::RestoreWindow);
        }
    }));

    let mut webview_opt = Some(webview);
    event_loop.run(move |event, _, control_flow| {
        let _keep_tray = &_tray_icon;
        *control_flow = ControlFlow::Wait;

        match event {
            Event::NewEvents(StartCause::Init) => {
                if !start_hidden {
                    window.set_minimized(false);
                    window.set_visible(true);
                    window.set_always_on_top(true);
                    window.set_focus();
                    window.set_always_on_top(false);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // Keep background download manager & Chrome bridge alive in tray
                window.set_visible(false);
            }
            Event::UserEvent(UserEvent::RestoreWindow) => {
                window.set_minimized(false);
                window.set_visible(true);
                window.set_always_on_top(true);
                window.set_focus();
                window.set_always_on_top(false);
            }
            Event::UserEvent(UserEvent::TrayMenu(mid)) => {
                if mid == id_open {
                    window.set_minimized(false);
                    window.set_visible(true);
                    window.set_always_on_top(true);
                    window.set_focus();
                    window.set_always_on_top(false);
                } else if mid == id_start_q {
                    manager.start_queue();
                } else if mid == id_pause_all {
                    manager.pause_all();
                } else if mid == id_folder {
                    let dir = manager.get_settings().download_dir;
                    let _ = open_path_shell(&dir);
                } else if mid == id_quit {
                    let _ = webview_opt.take();
                    manager.shutdown();
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::QuitApp) => {
                let _ = webview_opt.take();
                manager.shutdown();
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
