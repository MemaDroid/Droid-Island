use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone)]
pub struct AppEntry {
    pub name: String,
    pub path: String,
}

#[derive(Clone)]
pub struct Settings {
    pub consent: bool,
    pub autostart: bool,
    pub city: String,
    pub apps: Vec<AppEntry>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            consent: false,
            autostart: false,
            city: String::new(),
            apps: vec![
                AppEntry {
                    name: "Vesktop".into(),
                    path: r"%LOCALAPPDATA%\vesktop\vesktop.exe".into(),
                },
                AppEntry {
                    name: "Steam".into(),
                    path: r"C:\Program Files (x86)\Steam\steam.exe".into(),
                },
                AppEntry {
                    name: "Spotify".into(),
                    path: r"%APPDATA%\Spotify\Spotify.exe".into(),
                },
                AppEntry {
                    name: "Firefox".into(),
                    path: r"C:\Program Files\Mozilla Firefox\firefox.exe".into(),
                },
            ],
        }
    }
}

static SETTINGS: OnceLock<Mutex<Settings>> = OnceLock::new();

pub fn init() -> bool {
    let mut settings = Settings::default();
    let current_config = config_path();
    let is_first_droid_island_run = !current_config.exists();
    let source_text = fs::read_to_string(&current_config).or_else(|_| {
        let legacy = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("DynamicIsland")
            .join("settings.ini");
        fs::read_to_string(legacy)
    });
    if let Ok(source) = source_text {
        let mut apps = Vec::new();
        let mut apps_customized = false;
        for line in source.lines() {
            if let Some(value) = line.strip_prefix("consent=") {
                settings.consent = value == "1";
            } else if let Some(value) = line.strip_prefix("autostart=") {
                settings.autostart = value == "1";
            } else if let Some(value) = line.strip_prefix("city=") {
                settings.city = value.to_string();
            } else if line == "apps_customized=1" {
                apps_customized = true;
            } else if let Some(value) = line.strip_prefix("app=") {
                apps_customized = true;
                if let Some((name, path)) = value.split_once('\t') {
                    apps.push(AppEntry {
                        name: name.to_string(),
                        path: path.to_string(),
                    });
                }
            }
        }
        if apps_customized {
            settings.apps = apps;
        }
    }
    if is_first_droid_island_run {
        // Re-present the current privacy and startup choices once after the product rename.
        settings.consent = false;
        let old_notes = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("DynamicIsland")
            .join("notes.txt");
        let new_notes = note_path();
        if !new_notes.exists() {
            if let Some(parent) = new_notes.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(old_notes, new_notes);
        }
    }
    let consent = settings.consent;
    let _ = SETTINGS.set(Mutex::new(settings));
    if is_first_droid_island_run {
        update(|_| {});
    }
    consent
}

pub fn snapshot() -> Settings {
    SETTINGS
        .get_or_init(|| Mutex::new(Settings::default()))
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

pub fn update(f: impl FnOnce(&mut Settings)) {
    if let Ok(mut settings) = SETTINGS
        .get_or_init(|| Mutex::new(Settings::default()))
        .lock()
    {
        f(&mut settings);
        save(&settings);
    }
}

pub fn note_path() -> PathBuf {
    data_dir().join("notes.txt")
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("DroidIsland")
}

fn config_path() -> PathBuf {
    data_dir().join("settings.ini")
}

fn save(settings: &Settings) {
    let mut data = format!(
        "consent={}\nautostart={}\ncity={}\napps_customized=1\n",
        settings.consent as u8,
        settings.autostart as u8,
        settings.city.replace(['\r', '\n'], " ")
    );
    for app in &settings.apps {
        if !app.name.contains(['\r', '\n', '\t']) && !app.path.contains(['\r', '\n', '\t']) {
            data.push_str(&format!("app={}\t{}\n", app.name, app.path));
        }
    }
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, data);
}

pub fn add_app(path: String) {
    let name = PathBuf::from(&path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Приложение")
        .to_string();
    add_app_entry(name, path);
}

pub fn add_app_entry(name: String, path: String) {
    update(|s| {
        if s.apps.len() < 32
            && !s
                .apps
                .iter()
                .any(|app| app.path.eq_ignore_ascii_case(&path))
        {
            s.apps.push(AppEntry { name, path });
        }
    });
}

pub fn installed_apps() -> Vec<AppEntry> {
    fn visit(folder: &PathBuf, depth: usize, out: &mut Vec<AppEntry>) {
        if depth > 5 || out.len() >= 500 {
            return;
        }
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, depth + 1, out);
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if !ext.eq_ignore_ascii_case("lnk") && !ext.eq_ignore_ascii_case("exe") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let name = name.trim();
            if name.is_empty()
                || name.eq_ignore_ascii_case("desktop")
                || name.to_ascii_lowercase().contains("uninstall")
            {
                continue;
            }
            let path_text = path.to_string_lossy().to_string();
            if !out
                .iter()
                .any(|app| app.path.eq_ignore_ascii_case(&path_text))
            {
                out.push(AppEntry {
                    name: name.to_string(),
                    path: path_text,
                });
            }
        }
    }

    let mut apps = Vec::new();
    if let Some(root) = std::env::var_os("APPDATA") {
        visit(
            &PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"),
            0,
            &mut apps,
        );
    }
    if let Some(root) = std::env::var_os("PROGRAMDATA") {
        visit(
            &PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"),
            0,
            &mut apps,
        );
    }
    for app in Settings::default().apps {
        let path = app
            .path
            .replace("%APPDATA%", &std::env::var("APPDATA").unwrap_or_default())
            .replace(
                "%LOCALAPPDATA%",
                &std::env::var("LOCALAPPDATA").unwrap_or_default(),
            );
        if PathBuf::from(&path).exists() && !apps.iter().any(|x| x.path.eq_ignore_ascii_case(&path))
        {
            apps.push(AppEntry {
                name: app.name,
                path,
            });
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

pub fn remove_app(index: usize) {
    update(|s| {
        if index < s.apps.len() {
            s.apps.remove(index);
        }
    });
}

type Hkey = *mut core::ffi::c_void;
const HKEY_CURRENT_USER: Hkey = -2147483647isize as Hkey;
const KEY_SET_VALUE: u32 = 0x0002;
const REG_SZ: u32 = 1;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(
        key: Hkey,
        subkey: *const u16,
        reserved: u32,
        class: *mut u16,
        options: u32,
        access: u32,
        security: *mut core::ffi::c_void,
        result: *mut Hkey,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: Hkey,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    fn RegDeleteValueW(key: Hkey, name: *const u16) -> i32;
    fn RegCloseKey(key: Hkey) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleFileNameW(module: Hkey, filename: *mut u16, size: u32) -> u32;
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn set_autostart(enabled: bool) -> bool {
    let subkey = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide("DroidIsland");
    let old_name = wide("DynamicIsland");
    let mut key = std::ptr::null_mut();
    let mut disposition = 0u32;
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_SET_VALUE,
            std::ptr::null_mut(),
            &mut key,
            &mut disposition,
        )
    };
    if status != 0 || key.is_null() {
        return false;
    }
    unsafe {
        RegDeleteValueW(key, old_name.as_ptr());
    }
    let result = if enabled {
        let mut path = vec![0u16; 32768];
        let len = unsafe {
            GetModuleFileNameW(std::ptr::null_mut(), path.as_mut_ptr(), path.len() as u32)
        } as usize;
        if len == 0 || len >= path.len() {
            -1
        } else {
            path.truncate(len);
            let exe = String::from_utf16_lossy(&path);
            let command = wide(&format!("\"{}\"", exe));
            unsafe {
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    command.as_ptr().cast(),
                    (command.len() * 2) as u32,
                )
            }
        }
    } else {
        let code = unsafe { RegDeleteValueW(key, name.as_ptr()) };
        if code == 2 { 0 } else { code }
    };
    unsafe {
        RegCloseKey(key);
    }
    result == 0
}
