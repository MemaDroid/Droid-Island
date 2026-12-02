use std::sync::{Mutex, OnceLock};
type InternetHandle = *mut core::ffi::c_void;

#[derive(Clone, Default)]
pub struct Snapshot {
    pub status: u8,
    pub city: String,
    pub temperature: String,
    pub description: String,
}
static WEATHER: OnceLock<Mutex<Snapshot>> = OnceLock::new();

#[link(name = "wininet")]
unsafe extern "system" {
    fn InternetOpenW(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> InternetHandle;
    fn InternetOpenUrlW(
        session: InternetHandle,
        url: *const u16,
        headers: *const u16,
        headers_len: u32,
        flags: u32,
        context: usize,
    ) -> InternetHandle;
    fn InternetReadFile(file: InternetHandle, buffer: *mut u8, to_read: u32, read: *mut u32)
    -> i32;
    fn InternetCloseHandle(handle: InternetHandle) -> i32;
    fn InternetSetOptionW(
        handle: InternetHandle,
        option: u32,
        buffer: *const core::ffi::c_void,
        length: u32,
    ) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
pub fn snapshot() -> Snapshot {
    WEATHER
        .get_or_init(|| Mutex::new(Snapshot::default()))
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

fn encode_component(s: &str) -> String {
    let mut out = String::new();
    for byte in s.trim().bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn get(url: &str) -> Option<String> {
    let agent = wide("DroidIsland/1.0");
    let url = wide(url);
    let session =
        unsafe { InternetOpenW(agent.as_ptr(), 0, std::ptr::null(), std::ptr::null(), 0) };
    if session.is_null() {
        return None;
    }
    let timeout = 12_000u32;
    unsafe {
        InternetSetOptionW(session, 2, (&timeout as *const u32).cast(), 4);
        InternetSetOptionW(session, 6, (&timeout as *const u32).cast(), 4);
    }
    let flags = 0x8000_0000 | 0x0400_0000 | 0x0080_0000;
    let file = unsafe { InternetOpenUrlW(session, url.as_ptr(), std::ptr::null(), 0, flags, 0) };
    if file.is_null() {
        unsafe {
            InternetCloseHandle(session);
        }
        return None;
    }
    let mut output = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let mut read = 0u32;
        let ok =
            unsafe { InternetReadFile(file, buffer.as_mut_ptr(), buffer.len() as u32, &mut read) };
        if ok == 0 || read == 0 {
            break;
        }
        output.extend_from_slice(&buffer[..read as usize]);
        if output.len() > 1_000_000 {
            break;
        }
    }
    unsafe {
        InternetCloseHandle(file);
        InternetCloseHandle(session);
    }
    String::from_utf8(output).ok()
}

fn number_after(text: &str, key: &str) -> Option<String> {
    let mut search_from = 0;
    while let Some(relative) = text.get(search_from..)?.find(key) {
        let value_start = search_from + relative + key.len();
        let part = text.get(value_start..)?.trim_start();
        let len = part
            .char_indices()
            .take_while(|(_, c)| c.is_ascii_digit() || matches!(*c, '-' | '+' | '.' | 'e' | 'E'))
            .last()
            .map(|(i, c)| i + c.len_utf8());
        if let Some(len) = len {
            let number = &part[..len];
            let tail = part[len..].trim_start();
            if matches!(tail.chars().next(), Some(',' | '}' | ']')) {
                if number.parse::<f64>().is_ok() {
                    return Some(number.to_string());
                }
            }
        }
        search_from = value_start;
        if search_from >= text.len() {
            break;
        }
    }
    None
}

fn weather_description(code: i32) -> &'static str {
    match code {
        0 => "Ясно",
        1 => "Преимущественно ясно",
        2 => "Переменная облачность",
        3 => "Облачно",
        45 | 48 => "Туман",
        51 | 53 | 55 => "Морось",
        61 | 63 | 65 => "Дождь",
        71 | 73 | 75 => "Снег",
        80 | 81 | 82 => "Ливень",
        95 | 96 | 99 => "Гроза",
        _ => "Погода обновлена",
    }
}

pub fn fetch(city: &str) {
    let city = city.trim().to_string();
    let mut result = Snapshot {
        status: 3,
        city: city.clone(),
        ..Snapshot::default()
    };
    *WEATHER
        .get_or_init(|| Mutex::new(Snapshot::default()))
        .lock()
        .unwrap() = result.clone();
    if city.is_empty() {
        result.status = 2;
        set(result);
        return;
    }
    let geo_url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
        encode_component(&city)
    );
    let Some(geo) = get(&geo_url) else {
        result.status = 2;
        set(result);
        return;
    };
    let Some(lat) = number_after(&geo, "\"latitude\":") else {
        result.status = 2;
        set(result);
        return;
    };
    let Some(lon) = number_after(&geo, "\"longitude\":") else {
        result.status = 2;
        set(result);
        return;
    };
    let forecast_url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code&timezone=auto",
        lat, lon
    );
    let Some(forecast) = get(&forecast_url) else {
        result.status = 2;
        set(result);
        return;
    };
    let Some(temperature) = number_after(&forecast, "\"temperature_2m\":") else {
        result.status = 2;
        set(result);
        return;
    };
    let Some(code) =
        number_after(&forecast, "\"weather_code\":").and_then(|v| v.parse::<i32>().ok())
    else {
        result.status = 2;
        set(result);
        return;
    };
    result.status = 1;
    result.temperature = temperature;
    result.description = weather_description(code).to_string();
    set(result);
}

pub fn fetch_coordinates(latitude: f64, longitude: f64) {
    let mut result = Snapshot {
        status: 3,
        city: "Моё местоположение".into(),
        ..Snapshot::default()
    };
    set(result.clone());
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={latitude:.5}&longitude={longitude:.5}&current=temperature_2m,weather_code&timezone=auto"
    );
    let Some(response) = get(&url) else {
        result.status = 2;
        set(result);
        return;
    };
    let Some(temperature) = number_after(&response, "\"temperature_2m\":") else {
        result.status = 2;
        set(result);
        return;
    };
    let Some(code) =
        number_after(&response, "\"weather_code\":").and_then(|v| v.parse::<i32>().ok())
    else {
        result.status = 2;
        set(result);
        return;
    };
    result.status = 1;
    result.temperature = temperature;
    result.description = weather_description(code).into();
    set(result);
}

pub fn set_error(message: &str) {
    set(Snapshot {
        status: 2,
        city: message.into(),
        ..Snapshot::default()
    });
}

fn set(value: Snapshot) {
    if let Ok(mut state) = WEATHER
        .get_or_init(|| Mutex::new(Snapshot::default()))
        .lock()
    {
        *state = value;
    }
}
