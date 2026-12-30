use crate::models::{AppSettings, FolderPreset};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

pub const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Resolves the FastDL Studio root folder (handles `target/release/fastdl-rust.exe` and standalone deployment).
pub fn app_root_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..4 {
            if let Some(dir) = cur {
                if dir.join("Cargo.toml").is_file() || dir.join("data").is_dir() {
                    return dir;
                }
                cur = dir.parent().map(|p| p.to_path_buf());
            }
        }
        if let Some(p) = exe.parent() {
            return p.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    let dir = app_root_dir().join("data");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn webview_profile_dir() -> PathBuf {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(data_dir)
        .join("FastDLStudio")
        .join("webview_profile");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[cfg(target_os = "windows")]
pub fn current_desktop_name() -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetThreadDesktop(dwThreadId: u32) -> isize;
        fn GetUserObjectInformationW(
            hObj: isize,
            nIndex: i32,
            pvInfo: *mut u16,
            nLength: u32,
            lpnLengthNeeded: *mut u32,
        ) -> i32;
    }

    const UOI_NAME: i32 = 2;
    unsafe {
        let hdesk = GetThreadDesktop(GetCurrentThreadId());
        if hdesk == 0 {
            return String::new();
        }
        let mut buf = [0u16; 256];
        let mut needed: u32 = 0;
        let ok = GetUserObjectInformationW(
            hdesk,
            UOI_NAME,
            buf.as_mut_ptr(),
            (buf.len() * std::mem::size_of::<u16>()) as u32,
            &mut needed,
        );
        if ok == 0 {
            return String::new();
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }
}

#[cfg(not(target_os = "windows"))]
pub fn current_desktop_name() -> String {
    "Default".to_string()
}

pub fn legacy_python_dir() -> Option<PathBuf> {
    let root = app_root_dir();
    let mut candidates = Vec::new();
    if let Some(parent) = root.parent() {
        candidates.push(parent.join("FastVideoDownloader"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("FastVideoDownloader"));
        if let Some(p) = cwd.parent() {
            candidates.push(p.join("FastVideoDownloader"));
        }
    }
    candidates.into_iter().find(|p| p.is_dir())
}

fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(exe_name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

pub fn find_ytdlp() -> Option<PathBuf> {
    let root = app_root_dir();
    let local = root.join("bin").join("yt-dlp.exe");
    if local.is_file() {
        return Some(local);
    }
    if let Some(leg) = legacy_python_dir() {
        let venv_yt = leg.join(".venv").join("Scripts").join("yt-dlp.exe");
        if venv_yt.is_file() {
            return Some(venv_yt);
        }
        let bin_yt = leg.join("bin").join("yt-dlp.exe");
        if bin_yt.is_file() {
            return Some(bin_yt);
        }
    }
    find_in_path("yt-dlp.exe")
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    let root = app_root_dir();
    let local = root.join("bin").join("ffmpeg.exe");
    if local.is_file() {
        return Some(local);
    }
    if let Some(leg) = legacy_python_dir() {
        let bins = leg
            .join(".venv")
            .join("Lib")
            .join("site-packages")
            .join("imageio_ffmpeg")
            .join("binaries");
        if bins.is_dir() {
            let std_ff = bins.join("ffmpeg.exe");
            if std_ff.is_file() {
                return Some(std_ff);
            }
            if let Ok(entries) = std::fs::read_dir(&bins) {
                for ent in entries.flatten() {
                    let p = ent.path();
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.starts_with("ffmpeg") && name.ends_with(".exe") && p.is_file() {
                            // yt-dlp expects literal `ffmpeg.exe` if given directory, or full exe path
                            let _ = std::fs::copy(&p, &std_ff);
                            if std_ff.is_file() {
                                return Some(std_ff);
                            }
                            return Some(p);
                        }
                    }
                }
            }
        }
        let leg_bin = leg.join("bin").join("ffmpeg.exe");
        if leg_bin.is_file() {
            return Some(leg_bin);
        }
    }
    if let Some(p) = find_in_path("ffmpeg.exe") {
        return Some(p);
    }
    let fallback = PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe");
    if fallback.is_file() {
        return Some(fallback);
    }
    None
}

pub fn find_aria2() -> Option<PathBuf> {
    let root = app_root_dir();
    let local = root.join("bin").join("aria2c.exe");
    if local.is_file() {
        return Some(local);
    }
    if let Some(leg) = legacy_python_dir() {
        let leg_aria = leg.join("bin").join("aria2c.exe");
        if leg_aria.is_file() {
            return Some(leg_aria);
        }
    }
    find_in_path("aria2c.exe")
}

pub fn find_node() -> Option<PathBuf> {
    if let Some(p) = find_in_path("node.exe") {
        return Some(p);
    }
    let mut candidates = Vec::new();
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("node.EXE"));
        candidates.push(home.join("node.exe"));
    }
    candidates.push(PathBuf::from(r"C:\Program Files\nodejs\node.exe"));
    candidates.into_iter().find(|p| p.is_file())
}

pub fn new_hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn new_hidden_tokio_command<S: AsRef<std::ffi::OsStr>>(
    program: S,
) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn pick_folder_dialog(initial: Option<&str>) -> Option<String> {
    let mut dlg = rfd::FileDialog::new().set_title("Kayıt Klasörü Seçin — FastDL Studio");
    if let Some(dir) = initial {
        let p = Path::new(dir);
        if p.is_dir() {
            dlg = dlg.set_directory(p);
        }
    }
    dlg.pick_folder()
        .map(|p| p.to_string_lossy().to_string())
}

pub fn open_path_shell(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("Dosya veya klasör bulunamadı.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        new_hidden_command("cmd")
            .args(["/C", "start", "", path])
            .spawn()
            .map_err(|e| format!("Açılamadı: {}", e))?;
    }
    Ok(())
}

pub fn reveal_in_explorer(file_path: &str, fallback_dir: &str) -> Result<(), String> {
    let p = Path::new(file_path);
    #[cfg(target_os = "windows")]
    {
        if p.is_file() {
            let norm = file_path.replace('/', "\\");
            new_hidden_command("explorer")
                .args(["/select,", &norm])
                .spawn()
                .map_err(|e| format!("Gezgin açılamadı: {}", e))?;
            return Ok(());
        }
        if Path::new(fallback_dir).is_dir() {
            return open_path_shell(fallback_dir);
        }
    }
    Err("Hedef konum mevcut değil.".to_string())
}

pub fn get_folder_presets(settings: &AppSettings) -> Vec<FolderPreset> {
    let mut presets = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut push_unique = |label: &str, path: PathBuf, kind: &str| {
        let s = path.to_string_lossy().to_string();
        let key = s.to_ascii_lowercase();
        if !s.is_empty() && seen.insert(key) {
            presets.push(FolderPreset {
                label: label.to_string(),
                path: s,
                kind: kind.to_string(),
            });
        }
    };

    if !settings.download_dir.is_empty() {
        push_unique(
            "Varsayılan Klasör",
            PathBuf::from(&settings.download_dir),
            "default",
        );
    }
    if let Some(d) = dirs::download_dir() {
        push_unique("İndirilenler", d, "system");
    }
    if let Some(d) = dirs::desktop_dir() {
        push_unique("Masaüstü", d, "system");
    }
    if let Some(d) = dirs::video_dir() {
        push_unique("Videolar", d, "system");
    }
    if let Some(d) = dirs::audio_dir() {
        push_unique("Müzikler", d, "system");
    }
    if let Some(d) = dirs::document_dir() {
        push_unique("Belgeler", d, "system");
    }

    for r in &settings.recent_dirs {
        if !r.trim().is_empty() {
            let p = PathBuf::from(r.trim());
            let label = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(r)
                .to_string();
            push_unique(&label, p, "recent");
        }
    }

    presets
}

#[cfg(target_os = "windows")]
pub fn register_url_protocol() -> bool {
    use winreg::enums::*;
    use winreg::RegKey;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_str = exe.to_string_lossy();
    let cmd = format!("\"{}\" \"%1\"", exe_str);

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok((key, _)) = hkcu.create_subkey(r"Software\Classes\fastdl") else {
        return false;
    };
    let _ = key.set_value("", &"URL:FastDL Studio Protocol");
    let _ = key.set_value("URL Protocol", &"");

    let Ok((cmd_key, _)) = hkcu.create_subkey(r"Software\Classes\fastdl\shell\open\command") else {
        return false;
    };
    cmd_key.set_value("", &cmd).is_ok()
}

#[cfg(not(target_os = "windows"))]
pub fn register_url_protocol() -> bool {
    false
}

#[cfg(target_os = "windows")]
pub fn is_autostart_enabled() -> bool {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") else {
        return false;
    };
    let val: Result<String, _> = key.get_value("FastVideoDownloader");
    match val {
        Ok(s) => s.to_ascii_lowercase().contains("fastdl"),
        Err(_) => false,
    }
}

#[cfg(not(target_os = "windows"))]
pub fn is_autostart_enabled() -> bool {
    false
}

#[cfg(target_os = "windows")]
pub fn set_autostart(enable: bool) -> bool {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok((key, _)) = hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") else {
        return false;
    };
    if enable {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let cmd = format!("\"{}\" --background", exe.to_string_lossy());
        key.set_value("FastVideoDownloader", &cmd).is_ok()
    } else {
        let _ = key.delete_value("FastVideoDownloader");
        true
    }
}

#[cfg(not(target_os = "windows"))]
pub fn set_autostart(_enable: bool) -> bool {
    false
}
