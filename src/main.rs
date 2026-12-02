#![windows_subsystem = "windows"]

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED, RoInitialize};

mod media;
mod processes;
mod settings;
mod weather;

type Hwnd = *mut core::ffi::c_void;
type Hinstance = *mut core::ffi::c_void;
type Hdc = *mut core::ffi::c_void;
type Hbrush = *mut core::ffi::c_void;
type Hfont = *mut core::ffi::c_void;
type Hgdobj = *mut core::ffi::c_void;
type Hmenu = *mut core::ffi::c_void;
type Hicon = *mut core::ffi::c_void;
type Hcursor = *mut core::ffi::c_void;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_TIMER: u32 = 0x0113;
const WM_COMMAND: u32 = 0x0111;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_APP_WEATHER: u32 = 0x8001;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_AUTOHSCROLL: u32 = 0x0080;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_SHOWWINDOW: u32 = 0x0040;
const DT_LEFT: u32 = 0x0000;
const DT_CENTER: u32 = 0x0001;
const DT_RIGHT: u32 = 0x0002;
const DT_VCENTER: u32 = 0x0004;
const DT_SINGLELINE: u32 = 0x0020;
const TRANSPARENT: i32 = 1;
const FW_NORMAL: i32 = 400;
const FW_SEMIBOLD: i32 = 600;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: i32 = 2;

static PAGE: AtomicU8 = AtomicU8::new(0); // 0 island, 1 home, 2 quick launch, 3 widgets
static WIDGET: AtomicU8 = AtomicU8::new(0); // clock, memory, about
static NOTICE: AtomicBool = AtomicBool::new(false);
static HOVER: AtomicI32 = AtomicI32::new(0); // 0..1000
static OFFSET_X: AtomicI32 = AtomicI32::new(0);
static LAST_W: AtomicI32 = AtomicI32::new(0);
static LAST_H: AtomicI32 = AtomicI32::new(0);
static LAST_X: AtomicI32 = AtomicI32::new(i32::MIN);
static LAST_Y: AtomicI32 = AtomicI32::new(i32::MIN);
static NOTE_EDIT: AtomicIsize = AtomicIsize::new(0);
static CITY_EDIT: AtomicIsize = AtomicIsize::new(0);
static NOTE_DIRTY: AtomicBool = AtomicBool::new(false);
static APP_SEARCH_EDIT: AtomicIsize = AtomicIsize::new(0);
static APP_PICKER: AtomicBool = AtomicBool::new(false);
static LAUNCH_SCROLL: AtomicI32 = AtomicI32::new(0);
static CATALOG_SCROLL: AtomicI32 = AtomicI32::new(0);
static PROCESS_SCROLL: AtomicI32 = AtomicI32::new(0);
static TOOLS_SCROLL: AtomicI32 = AtomicI32::new(0);
static PROCESS_SEARCH_EDIT: AtomicIsize = AtomicIsize::new(0);
static PROCESS_NOTICE: OnceLock<Mutex<String>> = OnceLock::new();
static TOOL_CLOCK: OnceLock<Mutex<(u8, Option<Instant>, u64)>> = OnceLock::new();
static CONVERTER_MODE: AtomicU8 = AtomicU8::new(0);
static CALC_TEXT: OnceLock<Mutex<String>> = OnceLock::new();
static CALC_RESULT: AtomicBool = AtomicBool::new(false);
static NOTE_BRUSH: AtomicIsize = AtomicIsize::new(0);

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}
#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
}
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
struct PaintStruct {
    hdc: Hdc,
    erase: i32,
    paint: Rect,
    restore: i32,
    inc_update: i32,
    reserved: [u8; 32],
}
#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Hinstance,
    icon: Hicon,
    cursor: Hcursor,
    background: Hbrush,
    menu_name: *const u16,
    class_name: *const u16,
}
#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}
#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}
#[repr(C)]
struct OpenFileNameW {
    struct_size: u32,
    owner: Hwnd,
    instance: Hinstance,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    default_extension: *const u16,
    custom_data: isize,
    hook: *mut core::ffi::c_void,
    template_name: *const u16,
    reserved: *mut core::ffi::c_void,
    reserved2: u32,
    flags_ex: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Hmenu,
        instance: Hinstance,
        param: *mut core::ffi::c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, message: u32, w_param: usize, l_param: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn GetSystemMetrics(index: i32) -> i32;
    fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn SetWindowRgn(hwnd: Hwnd, region: Hgdobj, redraw: i32) -> i32;
    fn BeginPaint(hwnd: Hwnd, paint: *mut PaintStruct) -> Hdc;
    fn EndPaint(hwnd: Hwnd, paint: *const PaintStruct) -> i32;
    fn DrawTextW(hdc: Hdc, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    fn SetTimer(hwnd: Hwnd, id: usize, interval: u32, callback: *const core::ffi::c_void) -> usize;
    fn InvalidateRect(hwnd: Hwnd, rect: *const Rect, erase: i32) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn LoadCursorW(instance: Hinstance, name: *const u16) -> Hcursor;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn ShowWindow(hwnd: Hwnd, command: i32) -> i32;
    fn UpdateWindow(hwnd: Hwnd) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max: i32) -> i32;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn PostMessageW(hwnd: Hwnd, message: u32, w_param: usize, l_param: isize) -> i32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, kind: u32) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn FillRect(hdc: Hdc, rect: *const Rect, brush: Hbrush) -> i32;
    fn FillRgn(hdc: Hdc, region: Hgdobj, brush: Hbrush) -> i32;
    fn CreateSolidBrush(color: u32) -> Hbrush;
    fn DeleteObject(object: Hgdobj) -> i32;
    fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        ellipse_w: i32,
        ellipse_h: i32,
    ) -> Hgdobj;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_family: u32,
        face: *const u16,
    ) -> Hfont;
    fn SelectObject(hdc: Hdc, object: Hgdobj) -> Hgdobj;
    fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    fn SetBkColor(hdc: Hdc, color: u32) -> u32;
    fn Ellipse(hdc: Hdc, left: i32, top: i32, right: i32, bottom: i32) -> i32;
}
#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(data: *mut OpenFileNameW) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Hinstance;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    fn GetLocalTime(time: *mut SystemTime);
    fn GetDiskFreeSpaceExW(
        path: *const u16,
        available: *mut u64,
        total: *mut u64,
        free: *mut u64,
    ) -> i32;
    fn ExpandEnvironmentStringsW(src: *const u16, dst: *mut u16, size: u32) -> u32;
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: Hwnd,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        directory: *const u16,
        show: i32,
    ) -> Hinstance;
}
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: Hwnd, attribute: u32, value: *const i32, size: u32) -> i32;
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}
fn expanded() -> bool {
    PAGE.load(Ordering::Relaxed) != 0
}

fn base_dimensions() -> (i32, i32) {
    match PAGE.load(Ordering::Relaxed) {
        0 => (190, 52),
        6 => (470, 320),
        7 => (430, 230),
        2 => (430, 420),
        3 => (430, 420),
        4 => (430, 420),
        _ if expanded() => (430, 260),
        _ => (190, 52),
    }
}

unsafe fn apply_layout(hwnd: Hwnd) {
    let page = PAGE.load(Ordering::Relaxed);
    let hover = HOVER.load(Ordering::Relaxed).clamp(0, 1000);
    let (base_w, base_h) = base_dimensions();
    let width = base_w + (if page == 0 { 26 } else { 14 }) * hover / 1000;
    let height = base_h + 8 * hover / 1000;
    if LAST_W.load(Ordering::Relaxed) != width || LAST_H.load(Ordering::Relaxed) != height {
        let radius = if page == 0 { height / 2 } else { 42 };
        let region =
            unsafe { CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2) };
        if !region.is_null() {
            if unsafe { SetWindowRgn(hwnd, region, 1) } == 0 {
                unsafe {
                    DeleteObject(region);
                }
            }
        }
        LAST_W.store(width, Ordering::Relaxed);
        LAST_H.store(height, Ordering::Relaxed);
    }
    let screen_w = unsafe { GetSystemMetrics(0) };
    let offset = OFFSET_X.load(Ordering::Relaxed);
    let y = 10 + hover * 8 / 1000;
    let x = (screen_w - width) / 2 + offset;
    if LAST_X.load(Ordering::Relaxed) != x || LAST_Y.load(Ordering::Relaxed) != y {
        unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOZORDER,
            );
        }
        LAST_X.store(x, Ordering::Relaxed);
        LAST_Y.store(y, Ordering::Relaxed);
    }
}

unsafe fn animate_toward_cursor(hwnd: Hwnd) {
    if PAGE.load(Ordering::Relaxed) != 0 {
        return;
    }
    let mut point = Point { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return;
    }
    let screen_center = unsafe { GetSystemMetrics(0) } / 2;
    let dx = point.x - screen_center;
    let dy = (point.y - 62).max(0);
    let distance = ((dx * dx + dy * dy) as f64).sqrt();
    let target_hover = if point.y < 360 && distance < 290.0 {
        ((290.0 - distance) * 1000.0 / 290.0) as i32
    } else {
        0
    };
    let current_hover = HOVER.load(Ordering::Relaxed);
    let next_hover = current_hover + ((target_hover - current_hover) as f64 * 0.22).round() as i32;
    HOVER.store(
        if (target_hover - next_hover).abs() < 2 {
            target_hover
        } else {
            next_hover
        },
        Ordering::Relaxed,
    );
    let target_offset =
        ((dx as f64 * 0.48 * target_hover as f64 / 1000.0).round() as i32).clamp(-135, 135);
    let current_offset = OFFSET_X.load(Ordering::Relaxed);
    let next_offset =
        current_offset + ((target_offset - current_offset) as f64 * 0.18).round() as i32;
    OFFSET_X.store(
        if (target_offset - next_offset).abs() < 2 {
            target_offset
        } else {
            next_offset
        },
        Ordering::Relaxed,
    );
    unsafe {
        apply_layout(hwnd);
    }
}

unsafe fn draw_text(
    hdc: Hdc,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    px: i32,
    color: u32,
    weight: i32,
    align: u32,
) {
    let face = wide("Segoe UI");
    let font = unsafe { CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) };
    let previous = unsafe { SelectObject(hdc, font) };
    unsafe {
        SetTextColor(hdc, color);
        SetBkMode(hdc, TRANSPARENT);
        let value = wide(text);
        let mut rect = Rect {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        };
        DrawTextW(
            hdc,
            value.as_ptr(),
            -1,
            &mut rect,
            align | DT_SINGLELINE | DT_VCENTER,
        );
        SelectObject(hdc, previous);
        DeleteObject(font);
    }
}

unsafe fn rounded_fill(hdc: Hdc, x: i32, y: i32, width: i32, height: i32, color: u32, radius: i32) {
    let region =
        unsafe { CreateRoundRectRgn(x, y, x + width + 1, y + height + 1, radius * 2, radius * 2) };
    let brush = unsafe { CreateSolidBrush(color) };
    if !region.is_null() && !brush.is_null() {
        unsafe {
            FillRgn(hdc, region, brush);
        }
    }
    if !region.is_null() {
        unsafe {
            DeleteObject(region);
        }
    }
    if !brush.is_null() {
        unsafe {
            DeleteObject(brush);
        }
    }
}

unsafe fn draw_button(hdc: Hdc, x: i32, y: i32, width: i32, height: i32, title: &str, color: u32) {
    unsafe {
        rounded_fill(hdc, x, y, width, height, rgb(28, 33, 44), 14);
        let dot = CreateSolidBrush(color);
        let previous = SelectObject(hdc, dot);
        Ellipse(hdc, x + 16, y + height / 2 - 5, x + 26, y + height / 2 + 5);
        SelectObject(hdc, previous);
        DeleteObject(dot);
        draw_text(
            hdc,
            title,
            x + 38,
            y + 4,
            width - 48,
            height - 8,
            14,
            rgb(236, 240, 248),
            FW_SEMIBOLD,
            DT_LEFT,
        );
    }
}

unsafe fn date_time() -> (String, String) {
    let mut now: SystemTime = unsafe { zeroed() };
    unsafe {
        GetLocalTime(&mut now);
    }
    let weekdays = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Сб"];
    let weekday = weekdays[(now.day_of_week as usize).min(6)];
    (
        format!("{:02}:{:02}", now.hour, now.minute),
        format!("{}, {:02}.{:02}.{}", weekday, now.day, now.month, now.year),
    )
}

unsafe fn memory_info() -> Option<(String, u32)> {
    let mut memory = MemoryStatusEx {
        length: size_of::<MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    if unsafe { GlobalMemoryStatusEx(&mut memory) } == 0 {
        return None;
    }
    let total = memory.total_phys as f64 / 1_073_741_824.0;
    let used = (memory.total_phys - memory.avail_phys) as f64 / 1_073_741_824.0;
    Some((
        format!("{:.1} / {:.1} ГБ", used, total),
        memory.memory_load.min(100),
    ))
}

unsafe fn draw_memory_bar(hdc: Hdc, x: i32, y: i32, width: i32, percent: u32) {
    unsafe {
        rounded_fill(hdc, x, y, width, 9, rgb(42, 49, 63), 5);
    }
    let fill = (width as u32 * percent.min(100) / 100) as i32;
    if fill > 0 {
        unsafe {
            rounded_fill(hdc, x, y, fill, 9, rgb(117, 186, 255), 5);
        }
    }
}

fn calc_value() -> String {
    CALC_TEXT
        .get_or_init(|| Mutex::new(String::from("0")))
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

fn calc_press(key: &str) {
    if let Ok(mut value) = CALC_TEXT
        .get_or_init(|| Mutex::new(String::from("0")))
        .lock()
    {
        if key == "C" {
            *value = "0".into();
            CALC_RESULT.store(false, Ordering::Relaxed);
            return;
        }
        if key == "=" {
            let chars: Vec<(usize, char)> = value.char_indices().collect();
            if let Some((index, op)) = chars
                .iter()
                .skip(1)
                .find(|(_, c)| "+−×÷".contains(*c))
                .copied()
            {
                let left = value[..index].parse::<f64>().ok();
                let right = value[index + op.len_utf8()..].parse::<f64>().ok();
                if let (Some(a), Some(b)) = (left, right) {
                    let result = match op {
                        '+' => Some(a + b),
                        '−' => Some(a - b),
                        '×' => Some(a * b),
                        '÷' if b != 0.0 => Some(a / b),
                        _ => None,
                    };
                    *value = result
                        .map(|v| format!("{}", v))
                        .unwrap_or_else(|| "Ошибка".into());
                    CALC_RESULT.store(true, Ordering::Relaxed);
                }
            }
            return;
        }
        if "0123456789.".contains(key) {
            if CALC_RESULT.swap(false, Ordering::Relaxed) || value.as_str() == "Ошибка" {
                value.clear();
            }
            if value.as_str() == "0" && key != "." {
                value.clear();
            }
            if key == "." && value.is_empty() {
                value.push_str("0.");
                return;
            }
            if key != "."
                || !value
                    .rsplit(['+', '−', '×', '÷'])
                    .next()
                    .unwrap_or("")
                    .contains('.')
            {
                value.push_str(key);
            }
        } else if "+−×÷".contains(key) {
            CALC_RESULT.store(false, Ordering::Relaxed);
            if value.as_str() == "Ошибка" {
                value.clear();
            }
            if !value.is_empty() && !"+−×÷".contains(value.chars().last().unwrap_or(' ')) {
                value.push_str(key);
            }
        }
    }
}

unsafe fn draw_calculator(hdc: Hdc) {
    let value = calc_value();
    unsafe {
        rounded_fill(hdc, 20, 97, 390, 34, rgb(25, 30, 40), 12);
        draw_text(
            hdc,
            &value,
            30,
            99,
            368,
            30,
            17,
            rgb(239, 244, 252),
            FW_SEMIBOLD,
            DT_RIGHT,
        );
    }
    let keys = [
        ["7", "8", "9", "÷"],
        ["4", "5", "6", "×"],
        ["1", "2", "3", "−"],
        ["C", "0", "=", "+"],
    ];
    for (row, values) in keys.iter().enumerate() {
        for (col, key) in values.iter().enumerate() {
            let x = 20 + col as i32 * 98;
            let y = 139 + row as i32 * 36;
            let color = if *key == "=" {
                rgb(76, 135, 211)
            } else {
                rgb(29, 35, 46)
            };
            unsafe {
                draw_button(hdc, x, y, 88, 29, key, color);
            }
        }
    }
}

fn media_source(source: &str) -> String {
    let source = source.to_ascii_lowercase();
    if source.contains("spotify") {
        "Spotify".into()
    } else if source.contains("yandex") {
        "Яндекс Музыка".into()
    } else if source.contains("soundcloud") {
        "SoundCloud".into()
    } else if source.contains("chrome") || source.contains("msedge") || source.contains("firefox") {
        "Браузер".into()
    } else {
        source.chars().take(20).collect()
    }
}

unsafe fn draw_processes(hdc: Hdc) {
    let rows = visible_processes();
    unsafe {
        draw_text(
            hdc,
            "Процесс / PID",
            20,
            84,
            210,
            20,
            11,
            rgb(117, 186, 255),
            FW_SEMIBOLD,
            DT_LEFT,
        );
        draw_text(
            hdc,
            "ОЗУ · ЦП",
            215,
            84,
            85,
            20,
            10,
            rgb(117, 186, 255),
            FW_SEMIBOLD,
            DT_CENTER,
        );
        draw_text(
            hdc,
            "Файл",
            300,
            84,
            56,
            20,
            10,
            rgb(117, 186, 255),
            FW_SEMIBOLD,
            DT_CENTER,
        );
        draw_text(
            hdc,
            "Стоп",
            356,
            84,
            54,
            20,
            10,
            rgb(255, 157, 140),
            FW_SEMIBOLD,
            DT_CENTER,
        );
    }
    let process_scroll = PROCESS_SCROLL.load(Ordering::Relaxed).max(0) as usize;
    for (i, row) in rows.iter().skip(process_scroll).take(5).enumerate() {
        let y = 106 + i as i32 * 53;
        let name: String = row.name.chars().take(24).collect();
        unsafe {
            draw_text(
                hdc,
                &format!("{} · {}", name, row.pid),
                20,
                y,
                190,
                22,
                10,
                rgb(220, 226, 238),
                FW_NORMAL,
                DT_LEFT,
            );
            draw_text(
                hdc,
                &format!("{:.0}M · {:.0}%", row.memory_mb, row.cpu_percent),
                210,
                y,
                90,
                22,
                10,
                rgb(151, 161, 180),
                FW_NORMAL,
                DT_CENTER,
            );
            draw_button(hdc, 300, y - 1, 56, 29, "Файл", rgb(38, 45, 58));
            draw_button(hdc, 356, y - 1, 54, 29, "×", rgb(83, 45, 49));
        }
    }
    if rows.is_empty() {
        unsafe {
            draw_text(
                hdc,
                "Ничего не найдено",
                20,
                140,
                390,
                26,
                13,
                rgb(151, 161, 180),
                FW_NORMAL,
                DT_CENTER,
            );
        }
    }
    let notice = PROCESS_NOTICE
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    unsafe {
        draw_text(
            hdc,
            if notice.is_empty() {
                "Колёсико прокручивает список · процессы по ОЗУ"
            } else {
                &notice
            },
            20,
            380,
            390,
            20,
            10,
            if notice.is_empty() {
                rgb(119, 129, 148)
            } else {
                rgb(255, 185, 150)
            },
            FW_NORMAL,
            DT_CENTER,
        );
    }
}

unsafe fn control_text(hwnd: Hwnd) -> String {
    if hwnd.is_null() {
        return String::new();
    }
    let len = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut buffer = vec![0u16; len + 1];
    let copied =
        unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..copied])
}

static APP_CATALOG: OnceLock<Vec<settings::AppEntry>> = OnceLock::new();

fn app_query() -> String {
    unsafe { control_text(APP_SEARCH_EDIT.load(Ordering::Relaxed) as Hwnd) }
        .trim()
        .to_lowercase()
}

fn process_query() -> String {
    unsafe { control_text(PROCESS_SEARCH_EDIT.load(Ordering::Relaxed) as Hwnd) }
        .trim()
        .to_lowercase()
}

fn visible_processes() -> Vec<processes::Row> {
    let query = process_query();
    processes::snapshot()
        .into_iter()
        .filter(|r| {
            query.is_empty()
                || r.name.to_lowercase().contains(&query)
                || r.path.to_lowercase().contains(&query)
                || r.pid.to_string().contains(&query)
        })
        .collect()
}

fn scroll_offset(offset: &AtomicI32, max: usize, wheel_delta: i16) {
    if wheel_delta == 0 {
        return;
    }
    let steps = (wheel_delta.unsigned_abs() as i32 / 120).max(1);
    let change = if wheel_delta > 0 { -steps } else { steps };
    let _ = offset.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
        Some((current + change).clamp(0, max.min(i32::MAX as usize) as i32))
    });
}

unsafe fn sync_process_control(parent: Hwnd) {
    let mut edit = PROCESS_SEARCH_EDIT.load(Ordering::Relaxed) as Hwnd;
    if PAGE.load(Ordering::Relaxed) != 4 {
        if !edit.is_null() {
            unsafe {
                ShowWindow(edit, 0);
            }
        }
        return;
    }
    if edit.is_null() {
        let class = wide("EDIT");
        edit = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                wide("").as_ptr(),
                WS_CHILD | WS_BORDER | WS_VISIBLE | ES_AUTOHSCROLL,
                20,
                53,
                390,
                28,
                parent,
                104usize as Hmenu,
                GetModuleHandleW(null()),
                null_mut(),
            )
        };
        PROCESS_SEARCH_EDIT.store(edit as isize, Ordering::Relaxed);
    }
    if !edit.is_null() {
        unsafe {
            SetWindowPos(
                edit,
                null_mut(),
                20,
                53,
                390,
                28,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

fn visible_apps() -> Vec<(usize, settings::AppEntry)> {
    let query = app_query();
    settings::snapshot()
        .apps
        .into_iter()
        .enumerate()
        .filter(|(_, app)| query.is_empty() || app.name.to_lowercase().contains(&query))
        .collect()
}

fn visible_catalog_apps() -> Vec<settings::AppEntry> {
    let query = app_query();
    APP_CATALOG
        .get_or_init(settings::installed_apps)
        .iter()
        .cloned()
        .filter(|app| query.is_empty() || app.name.to_lowercase().contains(&query))
        .collect()
}

unsafe fn sync_app_controls(parent: Hwnd) {
    if PAGE.load(Ordering::Relaxed) != 2 {
        let edit = APP_SEARCH_EDIT.load(Ordering::Relaxed) as Hwnd;
        if !edit.is_null() {
            unsafe {
                ShowWindow(edit, 0);
            }
        }
        return;
    }
    let edit = APP_SEARCH_EDIT.load(Ordering::Relaxed) as Hwnd;
    let edit = if edit.is_null() {
        let class = wide("EDIT");
        let created = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                wide("").as_ptr(),
                WS_CHILD | WS_BORDER | WS_VISIBLE | ES_AUTOHSCROLL,
                20,
                53,
                285,
                28,
                parent,
                103usize as Hmenu,
                GetModuleHandleW(null()),
                null_mut(),
            )
        };
        APP_SEARCH_EDIT.store(created as isize, Ordering::Relaxed);
        created
    } else {
        edit
    };
    if !edit.is_null() {
        let (x, width) = if APP_PICKER.load(Ordering::Relaxed) {
            (105, 300)
        } else {
            (20, 285)
        };
        unsafe {
            SetWindowPos(
                edit,
                null_mut(),
                x,
                53,
                width,
                28,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

unsafe fn create_tool_controls(parent: Hwnd) {
    let edit_class = wide("EDIT");
    if NOTE_EDIT.load(Ordering::Relaxed) == 0 {
        let note = unsafe {
            CreateWindowExW(
                0,
                edit_class.as_ptr(),
                wide("").as_ptr(),
                WS_CHILD | WS_BORDER | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL,
                20,
                122,
                390,
                166,
                parent,
                101usize as Hmenu,
                GetModuleHandleW(null()),
                null_mut(),
            )
        };
        if !note.is_null() {
            if let Ok(text) = std::fs::read_to_string(settings::note_path()) {
                unsafe {
                    SetWindowTextW(note, wide(&text).as_ptr());
                }
            }
            NOTE_EDIT.store(note as isize, Ordering::Relaxed);
        }
    }
    if CITY_EDIT.load(Ordering::Relaxed) == 0 {
        let city = unsafe {
            CreateWindowExW(
                0,
                edit_class.as_ptr(),
                wide("").as_ptr(),
                WS_CHILD | WS_BORDER | WS_VISIBLE | ES_AUTOHSCROLL,
                80,
                98,
                194,
                30,
                parent,
                102usize as Hmenu,
                GetModuleHandleW(null()),
                null_mut(),
            )
        };
        if !city.is_null() {
            unsafe {
                SetWindowTextW(city, wide(&settings::snapshot().city).as_ptr());
            }
            CITY_EDIT.store(city as isize, Ordering::Relaxed);
        }
    }
}

unsafe fn save_notes() {
    if !NOTE_DIRTY.swap(false, Ordering::Relaxed) {
        return;
    }
    let edit = NOTE_EDIT.load(Ordering::Relaxed) as Hwnd;
    if edit.is_null() {
        return;
    }
    let text = unsafe { control_text(edit) };
    let path = settings::note_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, text);
}

unsafe fn sync_tool_controls(parent: Hwnd) {
    if PAGE.load(Ordering::Relaxed) != 3 {
        let notes = NOTE_EDIT.load(Ordering::Relaxed) as Hwnd;
        let city = CITY_EDIT.load(Ordering::Relaxed) as Hwnd;
        unsafe {
            if !notes.is_null() {
                ShowWindow(notes, 0);
            }
            if !city.is_null() {
                ShowWindow(city, 0);
            }
        }
        unsafe {
            SetFocus(parent);
        }
        return;
    }
    unsafe {
        create_tool_controls(parent);
    }
    let notes = NOTE_EDIT.load(Ordering::Relaxed) as Hwnd;
    let city = CITY_EDIT.load(Ordering::Relaxed) as Hwnd;
    unsafe {
        if !notes.is_null() {
            ShowWindow(
                notes,
                if PAGE.load(Ordering::Relaxed) == 3 && WIDGET.load(Ordering::Relaxed) == 0 {
                    5
                } else {
                    0
                },
            );
        }
        if !city.is_null() {
            ShowWindow(
                city,
                if PAGE.load(Ordering::Relaxed) == 3 && WIDGET.load(Ordering::Relaxed) == 2 {
                    5
                } else {
                    0
                },
            );
        }
        if PAGE.load(Ordering::Relaxed) == 3
            && WIDGET.load(Ordering::Relaxed) == 0
            && !notes.is_null()
        {
            SetFocus(notes);
        }
    }
}

unsafe fn request_weather(parent: Hwnd) {
    let city = unsafe { control_text(CITY_EDIT.load(Ordering::Relaxed) as Hwnd) };
    settings::update(|s| s.city = city.clone());
    let parent_handle = parent as isize;
    let _ = std::thread::Builder::new()
        .name("island-weather".into())
        .spawn(move || {
            weather::fetch(&city);
            unsafe {
                PostMessageW(parent_handle as Hwnd, WM_APP_WEATHER, 0, 0);
            }
        });
}

unsafe fn request_location_weather(parent: Hwnd) {
    let access = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }
        .ok()
        .and_then(|_| Geolocator::RequestAccessAsync().ok())
        .and_then(|operation| operation.join().ok());
    if access != Some(GeolocationAccessStatus::Allowed) {
        weather::set_error("Разреши геолокацию Windows или укажи город вручную");
        unsafe {
            InvalidateRect(parent, null(), 1);
        }
        return;
    }
    weather::set_error("Определяю местоположение…");
    let parent_handle = parent as isize;
    let _ = std::thread::Builder::new()
        .name("island-location-weather".into())
        .spawn(move || {
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            let result = Geolocator::new()
                .ok()
                .and_then(|locator| locator.GetGeopositionAsync().ok()?.join().ok())
                .and_then(|position| position.Coordinate().ok())
                .and_then(|coordinate| coordinate.Point().ok())
                .and_then(|point| point.Position().ok());
            if let Some(coords) = result {
                weather::fetch_coordinates(coords.Latitude, coords.Longitude);
            } else {
                weather::set_error("Не удалось получить GPS. Проверь настройки Windows");
            }
            unsafe {
                PostMessageW(parent_handle as Hwnd, WM_APP_WEATHER, 0, 0);
            }
        });
}

unsafe fn draw(hwnd: Hwnd) {
    let mut ps: PaintStruct = unsafe { zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let page = PAGE.load(Ordering::Relaxed);
    let (width, height) = base_dimensions();
    let bg = unsafe { CreateSolidBrush(rgb(13, 16, 24)) };
    let rect = Rect {
        left: 0,
        top: 0,
        right: width + 40,
        bottom: height + 20,
    };
    unsafe {
        FillRect(hdc, &rect, bg);
        DeleteObject(bg);
    }
    let accent = rgb(117, 186, 255);

    if page == 0 {
        let (time, _) = unsafe { date_time() };
        unsafe {
            let dot = CreateSolidBrush(accent);
            let previous = SelectObject(hdc, dot);
            Ellipse(hdc, 20, 22, 29, 31);
            SelectObject(hdc, previous);
            DeleteObject(dot);
            draw_text(
                hdc,
                &time,
                39,
                5,
                width - 53,
                height - 10,
                18,
                rgb(238, 242, 250),
                FW_SEMIBOLD,
                DT_CENTER,
            );
        }
    } else if page == 6 {
        unsafe {
            draw_text(
                hdc,
                "Разрешение Droid Island",
                24,
                20,
                420,
                38,
                23,
                rgb(240, 244, 252),
                FW_SEMIBOLD,
                DT_LEFT,
            );
            draw_text(
                hdc,
                "Приложение локально читает названия процессов и",
                25,
                77,
                420,
                22,
                13,
                rgb(210, 218, 231),
                FW_NORMAL,
                DT_LEFT,
            );
            draw_text(
                hdc,
                "их нагрузку ОЗУ/ЦП, чтобы показать топ процессов.",
                25,
                101,
                420,
                22,
                13,
                rgb(210, 218, 231),
                FW_NORMAL,
                DT_LEFT,
            );
            draw_text(
                hdc,
                "Заметки хранятся на этом ПК. Для авто-погоды Windows",
                25,
                132,
                420,
                22,
                13,
                rgb(210, 218, 231),
                FW_NORMAL,
                DT_LEFT,
            );
            draw_text(
                hdc,
                "запросит разрешение на местоположение. Координаты",
                25,
                156,
                425,
                22,
                13,
                rgb(210, 218, 231),
                FW_NORMAL,
                DT_LEFT,
            );
            draw_text(
                hdc,
                "будут отправлены Open-Meteo только для прогноза погоды.",
                25,
                180,
                425,
                22,
                13,
                rgb(210, 218, 231),
                FW_NORMAL,
                DT_LEFT,
            );
            draw_text(
                hdc,
                "Музыка использует медиасеанс Windows; процессы и заметки локальны.",
                25,
                204,
                420,
                22,
                12,
                rgb(151, 161, 180),
                FW_NORMAL,
                DT_LEFT,
            );
            draw_button(hdc, 25, 258, 184, 43, "Не принимаю", rgb(108, 118, 137));
            draw_button(hdc, 235, 258, 205, 43, "Принимаю", accent);
        }
    } else if page == 7 {
        unsafe {
            draw_text(
                hdc,
                "Запускать вместе с Windows?",
                25,
                30,
                380,
                39,
                22,
                rgb(240, 244, 252),
                FW_SEMIBOLD,
                DT_CENTER,
            );
            draw_text(
                hdc,
                "Выбор хранится только в профиле Windows.",
                25,
                87,
                380,
                24,
                13,
                rgb(151, 161, 180),
                FW_NORMAL,
                DT_CENTER,
            );
            draw_button(hdc, 25, 145, 184, 48, "Да, добавить", accent);
            draw_button(hdc, 221, 145, 184, 48, "Нет, спасибо", rgb(74, 83, 100));
        }
    } else {
        let tabs = [
            ("Домой", 7, 68, 1u8),
            ("Запуск", 80, 68, 2u8),
            ("Инстр.", 153, 68, 3u8),
            ("Процессы", 226, 80, 4u8),
            ("Медиа", 311, 68, 5u8),
        ];
        for (label, x, w, value) in tabs {
            let color = if page == value {
                rgb(240, 244, 252)
            } else {
                rgb(139, 148, 166)
            };
            unsafe {
                draw_text(hdc, label, x, 12, w, 32, 12, color, FW_SEMIBOLD, DT_CENTER);
            }
            if page == value {
                let line = Rect {
                    left: x + 18,
                    top: 44,
                    right: x + w - 18,
                    bottom: 46,
                };
                let brush = unsafe { CreateSolidBrush(accent) };
                unsafe {
                    FillRect(hdc, &line, brush);
                    DeleteObject(brush);
                }
            }
        }
        unsafe {
            draw_text(
                hdc,
                "×",
                width - 35,
                10,
                24,
                30,
                19,
                rgb(139, 148, 166),
                FW_NORMAL,
                DT_CENTER,
            );
        }

        if page == 1 {
            let (time, date) = unsafe { date_time() };
            unsafe {
                draw_text(
                    hdc,
                    &time,
                    24,
                    65,
                    175,
                    58,
                    39,
                    rgb(246, 248, 255),
                    FW_SEMIBOLD,
                    DT_LEFT,
                );
                draw_text(
                    hdc,
                    &date,
                    27,
                    122,
                    188,
                    25,
                    13,
                    rgb(151, 161, 180),
                    FW_NORMAL,
                    DT_LEFT,
                );
            }
            if let Some((used, percent)) = unsafe { memory_info() } {
                unsafe {
                    draw_text(
                        hdc,
                        "ОЗУ",
                        248,
                        78,
                        140,
                        22,
                        11,
                        accent,
                        FW_SEMIBOLD,
                        DT_LEFT,
                    );
                    draw_text(
                        hdc,
                        &used,
                        248,
                        101,
                        155,
                        26,
                        15,
                        rgb(231, 236, 246),
                        FW_SEMIBOLD,
                        DT_LEFT,
                    );
                    draw_memory_bar(hdc, 248, 139, 150, percent);
                    draw_text(
                        hdc,
                        &format!("Занято {}%", percent),
                        248,
                        151,
                        150,
                        20,
                        11,
                        rgb(145, 154, 172),
                        FW_NORMAL,
                        DT_LEFT,
                    );
                }
            }
            unsafe {
                draw_text(
                    hdc,
                    "Нажми на вкладку «Запуск», чтобы открыть приложение",
                    23,
                    203,
                    382,
                    22,
                    11,
                    rgb(119, 129, 148),
                    FW_NORMAL,
                    DT_LEFT,
                );
            }
        } else if page == 2 {
            if APP_PICKER.load(Ordering::Relaxed) {
                unsafe {
                    draw_button(hdc, 18, 51, 78, 29, "Назад", rgb(38, 45, 58));
                    draw_text(
                        hdc,
                        "Установленные приложения",
                        20,
                        84,
                        380,
                        22,
                        11,
                        rgb(139, 151, 171),
                        FW_NORMAL,
                        DT_LEFT,
                    );
                }
                let apps = visible_catalog_apps();
                let scroll = CATALOG_SCROLL.load(Ordering::Relaxed).max(0) as usize;
                for (i, app) in apps.iter().skip(scroll).take(6).enumerate() {
                    let y = 109 + i as i32 * 42;
                    unsafe {
                        draw_button(hdc, 20, y, 390, 37, &app.name, rgb(34, 41, 53));
                        draw_text(
                            hdc,
                            "+",
                            370,
                            y + 3,
                            30,
                            30,
                            18,
                            accent,
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                    }
                }
                if apps.is_empty() {
                    unsafe {
                        draw_text(
                            hdc,
                            "Не нашла ярлыков. Попробуй изменить поиск.",
                            20,
                            125,
                            390,
                            26,
                            12,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    }
                }
                unsafe {
                    draw_text(
                        hdc,
                        "Колёсико мыши прокручивает список приложений.",
                        20,
                        372,
                        390,
                        18,
                        10,
                        rgb(119, 129, 148),
                        FW_NORMAL,
                        DT_CENTER,
                    );
                }
            } else {
                unsafe {
                    draw_text(hdc, "⌕", 18, 51, 25, 29, 18, accent, FW_NORMAL, DT_CENTER);
                    rounded_fill(hdc, 320, 51, 90, 29, rgb(37, 65, 98), 12);
                    draw_text(
                        hdc,
                        "Добавить",
                        322,
                        51,
                        86,
                        29,
                        11,
                        rgb(226, 239, 255),
                        FW_SEMIBOLD,
                        DT_CENTER,
                    );
                }
                let apps = visible_apps();
                let colors = [
                    rgb(105, 167, 255),
                    rgb(152, 119, 255),
                    rgb(94, 218, 163),
                    rgb(255, 151, 93),
                    rgb(251, 117, 150),
                    rgb(230, 194, 86),
                ];
                let scroll = LAUNCH_SCROLL.load(Ordering::Relaxed).max(0) as usize * 2;
                for (i, (original, app)) in apps.iter().skip(scroll).take(12).enumerate() {
                    let col = i % 2;
                    let row = i / 2;
                    let x = if col == 0 { 20 } else { 222 };
                    let y = 90 + row as i32 * 45;
                    unsafe {
                        draw_button(hdc, x, y, 188, 39, &app.name, colors[i % colors.len()]);
                        draw_text(
                            hdc,
                            "×",
                            x + 163,
                            y + 5,
                            21,
                            26,
                            14,
                            rgb(125, 136, 155),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    }
                    let _ = original;
                }
                if apps.is_empty() {
                    unsafe {
                        draw_text(
                            hdc,
                            "Нет совпадений. Нажми «Добавить», чтобы выбрать программу.",
                            20,
                            125,
                            390,
                            28,
                            12,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    }
                } else {
                    unsafe {
                        draw_text(
                            hdc,
                            "Колёсико прокручивает · нажми ×, чтобы убрать приложение",
                            20,
                            372,
                            390,
                            18,
                            10,
                            rgb(119, 129, 148),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    }
                }
            }
        } else if page == 3 {
            let tool = WIDGET.load(Ordering::Relaxed);
            if tool == 255 {
                let labels = [
                    "Заметки",
                    "Калькулятор",
                    "Погода",
                    "Таймер",
                    "Секундомер",
                    "Конвертер",
                    "Система",
                    "Диски",
                    "Часы",
                    "Палитра",
                    "Процессы",
                    "Музыка",
                    "Загрузки",
                    "Настройки Windows",
                    "Диспетчер задач",
                    "Проводник",
                ];
                let colors = [
                    rgb(105, 167, 255),
                    rgb(152, 119, 255),
                    rgb(94, 218, 163),
                    rgb(255, 151, 93),
                    rgb(251, 117, 150),
                    rgb(230, 194, 86),
                ];
                unsafe {
                    draw_text(
                        hdc,
                        "Инструменты",
                        20,
                        53,
                        390,
                        22,
                        15,
                        rgb(226, 235, 248),
                        FW_SEMIBOLD,
                        DT_LEFT,
                    );
                }
                let tool_scroll = TOOLS_SCROLL.load(Ordering::Relaxed).max(0) as usize;
                for (slot, label) in labels.iter().enumerate().skip(tool_scroll).take(10) {
                    let local = slot - tool_scroll;
                    let x = if local % 2 == 0 { 20 } else { 222 };
                    let y = 79 + (local / 2) as i32 * 58;
                    let icon = [
                        "✎", "＋", "☼", "◷", "◴", "⇄", "▤", "▣", "◷", "●", "▥", "♫", "↓", "⚙", "▦",
                        "▣",
                    ][slot];
                    unsafe {
                        rounded_fill(hdc, x, y, 188, 52, rgb(29, 36, 49), 13);
                        rounded_fill(hdc, x, y + 10, 3, 32, colors[slot % colors.len()], 2);
                        draw_text(
                            hdc,
                            icon,
                            x + 10,
                            y + 9,
                            28,
                            34,
                            14,
                            colors[slot % colors.len()],
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        draw_text(
                            hdc,
                            label,
                            x + 45,
                            y + 11,
                            134,
                            30,
                            12,
                            rgb(226, 233, 245),
                            FW_SEMIBOLD,
                            DT_LEFT | DT_VCENTER,
                        );
                    }
                }
                unsafe {
                    draw_text(
                        hdc,
                        "Колёсико мыши прокручивает список инструментов",
                        20,
                        383,
                        390,
                        18,
                        10,
                        rgb(116, 128, 150),
                        FW_NORMAL,
                        DT_CENTER,
                    );
                }
            } else {
                unsafe {
                    draw_button(hdc, 16, 51, 90, 29, "‹ Инструменты", rgb(38, 45, 58));
                    draw_text(
                        hdc,
                        [
                            "Заметки",
                            "Калькулятор",
                            "Погода",
                            "Таймер",
                            "Секундомер",
                            "Конвертер",
                            "Система",
                            "Диски",
                            "Часы",
                            "Палитра",
                        ][tool.min(9) as usize],
                        120,
                        51,
                        290,
                        29,
                        13,
                        rgb(226, 235, 248),
                        FW_SEMIBOLD,
                        DT_LEFT | DT_VCENTER,
                    );
                }
                match tool {
                    0 => unsafe {
                        draw_text(
                            hdc,
                            "Заметки сохраняются на этом компьютере.",
                            25,
                            94,
                            380,
                            24,
                            12,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_LEFT,
                        );
                    },
                    1 => unsafe {
                        draw_calculator(hdc);
                    },
                    2 => unsafe {
                        draw_text(
                            hdc,
                            "Город:",
                            22,
                            98,
                            70,
                            28,
                            12,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_LEFT,
                        );
                        draw_button(hdc, 286, 98, 116, 32, "По городу", accent);
                        draw_button(hdc, 286, 136, 116, 30, "Моё место", rgb(42, 58, 78));
                        let weather = weather::snapshot();
                        if weather.status == 0 {
                            draw_text(
                                hdc,
                                "Введи город и нажми «По городу».",
                                22,
                                178,
                                380,
                                26,
                                13,
                                rgb(151, 161, 180),
                                FW_NORMAL,
                                DT_CENTER,
                            );
                        } else if weather.status == 3 {
                            draw_text(
                                hdc,
                                "Загружаю прогноз…",
                                22,
                                178,
                                380,
                                26,
                                13,
                                rgb(151, 161, 180),
                                FW_NORMAL,
                                DT_CENTER,
                            );
                        } else if weather.status == 1 {
                            draw_text(
                                hdc,
                                &format!("{} · {}°C", weather.city, weather.temperature),
                                22,
                                174,
                                380,
                                34,
                                20,
                                rgb(231, 239, 251),
                                FW_SEMIBOLD,
                                DT_CENTER,
                            );
                            draw_text(
                                hdc,
                                &weather.description,
                                22,
                                210,
                                380,
                                24,
                                13,
                                rgb(151, 161, 180),
                                FW_NORMAL,
                                DT_CENTER,
                            );
                        } else {
                            draw_text(
                                hdc,
                                if weather.city.is_empty() {
                                    "Не удалось получить прогноз. Проверь город и интернет."
                                } else {
                                    &weather.city
                                },
                                22,
                                178,
                                380,
                                26,
                                12,
                                rgb(255, 168, 143),
                                FW_NORMAL,
                                DT_CENTER,
                            );
                        }
                    },
                    3 => {
                        let state = TOOL_CLOCK
                            .get_or_init(|| Mutex::new((3, None, 300)))
                            .lock()
                            .unwrap();
                        let seconds = if let Some(start) = state.1 {
                            state.2.saturating_sub(start.elapsed().as_secs())
                        } else {
                            state.2
                        };
                        unsafe {
                            draw_text(
                                hdc,
                                &format!("{:02}:{:02}", seconds / 60, seconds % 60),
                                20,
                                128,
                                390,
                                68,
                                42,
                                rgb(237, 242, 252),
                                FW_SEMIBOLD,
                                DT_CENTER,
                            );
                            draw_button(
                                hdc,
                                90,
                                224,
                                105,
                                40,
                                if state.1.is_some() {
                                    "Пауза"
                                } else {
                                    "Старт"
                                },
                                accent,
                            );
                            draw_button(hdc, 220, 224, 105, 40, "Сбросить", rgb(38, 45, 58));
                            draw_text(
                                hdc,
                                "Таймер на 5 минут",
                                20,
                                282,
                                390,
                                24,
                                12,
                                rgb(151, 161, 180),
                                FW_NORMAL,
                                DT_CENTER,
                            );
                        }
                    }
                    4 => {
                        let state = TOOL_CLOCK
                            .get_or_init(|| Mutex::new((4, None, 0)))
                            .lock()
                            .unwrap();
                        let seconds = state.2 + state.1.map(|i| i.elapsed().as_secs()).unwrap_or(0);
                        unsafe {
                            draw_text(
                                hdc,
                                &format!(
                                    "{:02}:{:02}.{:02}",
                                    seconds / 60,
                                    seconds % 60,
                                    (Instant::now().elapsed().as_millis() % 1000) / 10
                                ),
                                20,
                                128,
                                390,
                                68,
                                38,
                                rgb(237, 242, 252),
                                FW_SEMIBOLD,
                                DT_CENTER,
                            );
                            draw_button(
                                hdc,
                                90,
                                224,
                                105,
                                40,
                                if state.1.is_some() {
                                    "Пауза"
                                } else {
                                    "Старт"
                                },
                                accent,
                            );
                            draw_button(hdc, 220, 224, 105, 40, "Сбросить", rgb(38, 45, 58));
                            draw_text(
                                hdc,
                                "Секундомер",
                                20,
                                282,
                                390,
                                24,
                                12,
                                rgb(151, 161, 180),
                                FW_NORMAL,
                                DT_CENTER,
                            );
                        }
                    }
                    5 => unsafe {
                        let mode = CONVERTER_MODE.load(Ordering::Relaxed);
                        draw_text(
                            hdc,
                            "Конвертер величин",
                            20,
                            105,
                            390,
                            30,
                            18,
                            rgb(237, 242, 252),
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        draw_button(
                            hdc,
                            22,
                            148,
                            116,
                            34,
                            "Км → мили",
                            if mode == 0 { accent } else { rgb(38, 45, 58) },
                        );
                        draw_button(
                            hdc,
                            157,
                            148,
                            116,
                            34,
                            "Кг → фунты",
                            if mode == 1 { accent } else { rgb(38, 45, 58) },
                        );
                        draw_button(
                            hdc,
                            292,
                            148,
                            116,
                            34,
                            "°C → °F",
                            if mode == 2 { accent } else { rgb(38, 45, 58) },
                        );
                        let (value, result) = match mode {
                            0 => ("5 км", "= 3,11 мили"),
                            1 => ("5 кг", "= 11,02 фунта"),
                            _ => ("20 °C", "= 68 °F"),
                        };
                        draw_text(
                            hdc,
                            value,
                            25,
                            209,
                            160,
                            35,
                            22,
                            rgb(237, 242, 252),
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        draw_text(
                            hdc,
                            result,
                            202,
                            209,
                            200,
                            35,
                            22,
                            accent,
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        draw_text(
                            hdc,
                            "Нажми категорию, чтобы показать пример пересчёта",
                            20,
                            235,
                            390,
                            38,
                            11,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    },
                    6 => unsafe {
                        draw_text(
                            hdc,
                            "Сведения о системе",
                            20,
                            100,
                            390,
                            30,
                            18,
                            rgb(237, 242, 252),
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        draw_text(
                            hdc,
                            &format!(
                                "Процессор: {} потоков",
                                std::env::var("NUMBER_OF_PROCESSORS")
                                    .unwrap_or_else(|_| "?".into())
                            ),
                            30,
                            150,
                            370,
                            26,
                            13,
                            rgb(215, 224, 239),
                            FW_NORMAL,
                            DT_LEFT,
                        );
                        if let Some((ram, pct)) = unsafe { memory_info() } {
                            draw_text(
                                hdc,
                                &format!("ОЗУ: {ram} · занято {pct}%"),
                                30,
                                184,
                                370,
                                26,
                                13,
                                rgb(215, 224, 239),
                                FW_NORMAL,
                                DT_LEFT,
                            );
                        }
                        draw_text(
                            hdc,
                            "Данные обновляются локально",
                            20,
                            250,
                            390,
                            24,
                            11,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    },
                    7 => unsafe {
                        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
                        let root = wide(&format!("{}\\", drive));
                        let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
                        let has_space = GetDiskFreeSpaceExW(
                            root.as_ptr(),
                            &mut available,
                            &mut total,
                            &mut free,
                        ) != 0;
                        draw_text(
                            hdc,
                            "Свободное место",
                            20,
                            100,
                            390,
                            30,
                            18,
                            rgb(237, 242, 252),
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        draw_text(
                            hdc,
                            &format!("Системный диск: {drive}"),
                            30,
                            150,
                            370,
                            26,
                            13,
                            rgb(215, 224, 239),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                        if has_space {
                            draw_text(
                                hdc,
                                &format!(
                                    "Свободно {:.1} ГБ из {:.1} ГБ",
                                    available as f64 / 1_073_741_824.0,
                                    total as f64 / 1_073_741_824.0
                                ),
                                24,
                                194,
                                382,
                                32,
                                15,
                                accent,
                                FW_SEMIBOLD,
                                DT_CENTER,
                            );
                        } else {
                            draw_text(
                                hdc,
                                "Сведения о диске недоступны",
                                24,
                                194,
                                382,
                                32,
                                12,
                                rgb(255, 168, 143),
                                FW_NORMAL,
                                DT_CENTER,
                            );
                        }
                        draw_text(
                            hdc,
                            "Показывает свободное место на системном диске Windows",
                            24,
                            246,
                            382,
                            38,
                            11,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    },
                    8 => unsafe {
                        let (time, date) = date_time();
                        draw_text(
                            hdc,
                            &time,
                            20,
                            120,
                            390,
                            65,
                            42,
                            rgb(237, 242, 252),
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        draw_text(
                            hdc,
                            &date,
                            20,
                            190,
                            390,
                            28,
                            14,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                        draw_text(
                            hdc,
                            "Локальное время Windows",
                            20,
                            243,
                            390,
                            24,
                            11,
                            accent,
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    },
                    9 => unsafe {
                        let palette = [
                            rgb(105, 167, 255),
                            rgb(152, 119, 255),
                            rgb(94, 218, 163),
                            rgb(255, 151, 93),
                            rgb(251, 117, 150),
                            rgb(230, 194, 86),
                        ];
                        draw_text(
                            hdc,
                            "Цветовая палитра",
                            20,
                            98,
                            390,
                            28,
                            18,
                            rgb(237, 242, 252),
                            FW_SEMIBOLD,
                            DT_CENTER,
                        );
                        for (i, c) in palette.iter().enumerate() {
                            rounded_fill(hdc, 28 + i as i32 * 63, 157, 54, 60, *c, 14);
                        }
                        draw_text(
                            hdc,
                            "Готовые акцентные цвета для оформления",
                            20,
                            237,
                            390,
                            25,
                            12,
                            rgb(151, 161, 180),
                            FW_NORMAL,
                            DT_CENTER,
                        );
                    },
                    _ => {}
                }
            }
        } else if page == 4 {
            unsafe {
                draw_processes(hdc);
            }
        } else if page == 5 {
            let state = media::state();
            if state.title.is_empty() {
                unsafe {
                    draw_text(
                        hdc,
                        "Нет активного медиасеанса Windows",
                        22,
                        86,
                        386,
                        34,
                        16,
                        rgb(213, 220, 232),
                        FW_SEMIBOLD,
                        DT_CENTER,
                    );
                }
            } else {
                unsafe {
                    draw_text(
                        hdc,
                        &state.title,
                        24,
                        78,
                        382,
                        30,
                        18,
                        rgb(240, 244, 252),
                        FW_SEMIBOLD,
                        DT_CENTER,
                    );
                    draw_text(
                        hdc,
                        &format!("{} · {}", state.artist, media_source(&state.source)),
                        24,
                        108,
                        382,
                        23,
                        12,
                        rgb(151, 161, 180),
                        FW_NORMAL,
                        DT_CENTER,
                    );
                    draw_text(
                        hdc,
                        if state.playing {
                            "Сейчас играет"
                        } else {
                            "На паузе"
                        },
                        24,
                        137,
                        382,
                        22,
                        11,
                        accent,
                        FW_SEMIBOLD,
                        DT_CENTER,
                    );
                    draw_button(hdc, 93, 175, 72, 38, "◀", rgb(36, 42, 54));
                    draw_button(
                        hdc,
                        179,
                        175,
                        72,
                        38,
                        if state.playing { "Ⅱ" } else { "▶" },
                        accent,
                    );
                    draw_button(hdc, 265, 175, 72, 38, "▶|", rgb(36, 42, 54));
                }
            }
            unsafe {
                draw_text(
                    hdc,
                    "Управление через системный медиасеанс Windows",
                    20,
                    222,
                    390,
                    20,
                    10,
                    rgb(119, 129, 148),
                    FW_NORMAL,
                    DT_CENTER,
                );
            }
        }
    }
    unsafe {
        EndPaint(hwnd, &ps);
    }
}

fn expand_env(path: &str) -> Vec<u16> {
    let source = wide(path);
    let needed = unsafe { ExpandEnvironmentStringsW(source.as_ptr(), null_mut(), 0) };
    if needed == 0 {
        return source;
    }
    let mut target = vec![0u16; needed as usize];
    let written =
        unsafe { ExpandEnvironmentStringsW(source.as_ptr(), target.as_mut_ptr(), needed) };
    if written > 0 && (written as usize) <= target.len() {
        target.truncate(written as usize);
        target
    } else {
        source
    }
}

unsafe fn launch_app(hwnd: Hwnd, index: usize) -> bool {
    let apps = settings::snapshot().apps;
    let Some(app) = apps.get(index) else {
        return false;
    };
    let file = expand_env(&app.path);
    let verb = wide("open");
    let result = unsafe { ShellExecuteW(hwnd, verb.as_ptr(), file.as_ptr(), null(), null(), 1) };
    result as isize > 32
}

unsafe fn add_app_dialog(hwnd: Hwnd) {
    let filter = wide("Программы (*.exe)\0*.exe\0Все файлы\0*.*\0");
    let title = wide("Добавить приложение в быстрый запуск");
    let mut file = vec![0u16; 32768];
    let mut ofn = OpenFileNameW {
        struct_size: size_of::<OpenFileNameW>() as u32,
        owner: hwnd,
        instance: null_mut(),
        filter: filter.as_ptr(),
        custom_filter: null_mut(),
        max_custom_filter: 0,
        filter_index: 1,
        file: file.as_mut_ptr(),
        max_file: file.len() as u32,
        file_title: null_mut(),
        max_file_title: 0,
        initial_dir: null(),
        title: title.as_ptr(),
        flags: 0x00001000 | 0x00000800 | 0x00000004,
        file_offset: 0,
        file_extension: 0,
        default_extension: null(),
        custom_data: 0,
        hook: null_mut(),
        template_name: null(),
        reserved: null_mut(),
        reserved2: 0,
        flags_ex: 0,
    };
    if unsafe { GetOpenFileNameW(&mut ofn) } != 0 {
        let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
        let path = String::from_utf16_lossy(&file[..end]);
        if !path.is_empty() {
            settings::add_app(path);
        }
    }
}

fn get_click_xy(l_param: isize) -> (i32, i32) {
    (
        (l_param as u16 as i16) as i32,
        (((l_param >> 16) as u16) as i16) as i32,
    )
}

unsafe fn handle_click(hwnd: Hwnd, l_param: isize) {
    let (x, y) = get_click_xy(l_param);
    let page = PAGE.load(Ordering::Relaxed);
    if page == 0 {
        PAGE.store(1, Ordering::Relaxed);
        unsafe {
            sync_tool_controls(hwnd);
        }
        unsafe {
            apply_layout(hwnd);
            InvalidateRect(hwnd, null(), 1);
        }
        return;
    }
    if page == 6 {
        if (258..302).contains(&y) && (25..209).contains(&x) {
            unsafe {
                DestroyWindow(hwnd);
            }
            return;
        }
        if (258..302).contains(&y) && (235..440).contains(&x) {
            settings::update(|s| s.consent = true);
            PAGE.store(7, Ordering::Relaxed);
        }
    } else if page == 7 {
        if (145..193).contains(&y) && (25..209).contains(&x) {
            let ok = settings::set_autostart(true);
            settings::update(|s| {
                s.consent = true;
                s.autostart = ok;
            });
            PAGE.store(1, Ordering::Relaxed);
            media::start();
        } else if (145..193).contains(&y) && (221..405).contains(&x) {
            let _ = settings::set_autostart(false);
            settings::update(|s| {
                s.consent = true;
                s.autostart = false;
            });
            PAGE.store(1, Ordering::Relaxed);
            media::start();
        }
    } else if x >= 390 && y <= 48 {
        unsafe {
            save_notes();
            DestroyWindow(hwnd);
        }
        return;
    } else if y <= 48 {
        unsafe {
            save_notes();
        }
        if x < 78 {
            PAGE.store(1, Ordering::Relaxed);
        } else if x < 151 {
            PAGE.store(2, Ordering::Relaxed);
            NOTICE.store(false, Ordering::Relaxed);
            APP_PICKER.store(false, Ordering::Relaxed);
            LAUNCH_SCROLL.store(0, Ordering::Relaxed);
            CATALOG_SCROLL.store(0, Ordering::Relaxed);
        } else if x < 225 {
            PAGE.store(3, Ordering::Relaxed);
            WIDGET.store(255, Ordering::Relaxed);
            TOOLS_SCROLL.store(0, Ordering::Relaxed);
        } else if x < 308 {
            PAGE.store(4, Ordering::Relaxed);
            processes::refresh();
        } else {
            PAGE.store(5, Ordering::Relaxed);
        }
        unsafe {
            sync_tool_controls(hwnd);
            sync_app_controls(hwnd);
            sync_process_control(hwnd);
        }
    } else if page == 2 {
        if APP_PICKER.load(Ordering::Relaxed) {
            if (51..82).contains(&y) && (18..97).contains(&x) {
                APP_PICKER.store(false, Ordering::Relaxed);
                LAUNCH_SCROLL.store(0, Ordering::Relaxed);
                let edit = APP_SEARCH_EDIT.load(Ordering::Relaxed) as Hwnd;
                if !edit.is_null() {
                    unsafe {
                        SetWindowTextW(edit, wide("").as_ptr());
                    }
                }
            } else if (109..365).contains(&y) && (20..410).contains(&x) {
                let row = ((y - 109) / 42) as usize;
                if (y - 109) % 42 < 37 {
                    let app_index = CATALOG_SCROLL.load(Ordering::Relaxed).max(0) as usize + row;
                    if let Some(app) = visible_catalog_apps().get(app_index) {
                        settings::add_app_entry(app.name.clone(), app.path.clone());
                    }
                }
            }
        } else {
            if (51..82).contains(&y) && (320..410).contains(&x) {
                APP_PICKER.store(true, Ordering::Relaxed);
                CATALOG_SCROLL.store(0, Ordering::Relaxed);
                let edit = APP_SEARCH_EDIT.load(Ordering::Relaxed) as Hwnd;
                if !edit.is_null() {
                    unsafe {
                        SetWindowTextW(edit, wide("").as_ptr());
                    }
                }
                let _ = APP_CATALOG.get_or_init(settings::installed_apps);
            } else if (90..354).contains(&y) {
                let row = ((y - 90) / 45) as usize;
                let col = if (20..208).contains(&x) {
                    Some(0)
                } else if (222..410).contains(&x) {
                    Some(1)
                } else {
                    None
                };
                if let Some(col) = col {
                    if (y - 90) % 45 < 39 {
                        let visible = visible_apps();
                        let visible_index = row * 2 + col;
                        let selected_index = LAUNCH_SCROLL.load(Ordering::Relaxed).max(0) as usize
                            * 2
                            + visible_index;
                        if let Some((original_index, _)) = visible.get(selected_index) {
                            let card_x = if col == 0 { 20 } else { 222 };
                            if x >= card_x + 160 {
                                settings::remove_app(*original_index);
                                LAUNCH_SCROLL.store(0, Ordering::Relaxed);
                            } else if unsafe { launch_app(hwnd, *original_index) } {
                                PAGE.store(0, Ordering::Relaxed);
                                NOTICE.store(false, Ordering::Relaxed);
                            } else {
                                NOTICE.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                }
            }
        }
    } else if page == 4 && (106..371).contains(&y) {
        let index =
            PROCESS_SCROLL.load(Ordering::Relaxed).max(0) as usize + ((y - 106) / 53) as usize;
        if let Some(row) = visible_processes()
            .get(index)
            .filter(|_| (y - 106) / 53 < 5)
            .cloned()
        {
            if (300..356).contains(&x) {
                if row.path.is_empty() {
                    *PROCESS_NOTICE
                        .get_or_init(|| Mutex::new(String::new()))
                        .lock()
                        .unwrap() = "Путь недоступен для этого процесса".into();
                } else {
                    let params = wide(&format!("/select,\"{}\"", row.path));
                    unsafe {
                        ShellExecuteW(
                            hwnd,
                            wide("open").as_ptr(),
                            wide("explorer.exe").as_ptr(),
                            params.as_ptr(),
                            null(),
                            1,
                        );
                    }
                }
            } else if (356..410).contains(&x) {
                let path = if row.path.is_empty() {
                    "Путь недоступен"
                } else {
                    row.path.as_str()
                };
                let prompt = wide(&format!(
                    "Завершить процесс {} (PID {})?\n\n{}",
                    row.name, row.pid, path
                ));
                if unsafe {
                    MessageBoxW(
                        hwnd,
                        prompt.as_ptr(),
                        wide("Подтверждение завершения процесса").as_ptr(),
                        4 | 0x30,
                    )
                } == 6
                {
                    let result = processes::terminate(row.pid, &row.name)
                        .map(|_| "Процесс завершён".to_string())
                        .unwrap_or_else(|e| e);
                    *PROCESS_NOTICE
                        .get_or_init(|| Mutex::new(String::new()))
                        .lock()
                        .unwrap() = result;
                    processes::refresh();
                }
            }
        }
    } else if page == 3
        && WIDGET.load(Ordering::Relaxed) == 255
        && (79..363).contains(&y)
        && ((20..208).contains(&x) || (222..410).contains(&x))
        && ((y - 79) % 58 < 52)
    {
        let col = if x < 208 { 0 } else { 1 };
        let row = ((y - 79) / 58) as usize;
        let offset = TOOLS_SCROLL.load(Ordering::Relaxed).max(0) as usize;
        let index = (offset + row * 2 + col) as u8;
        if index == 10 {
            PAGE.store(4, Ordering::Relaxed);
            processes::refresh();
        } else if index == 11 {
            PAGE.store(5, Ordering::Relaxed);
        } else if index >= 12 {
            let target = match index {
                12 => "shell:Downloads",
                13 => "ms-settings:",
                14 => "taskmgr.exe",
                _ => "explorer.exe",
            };
            unsafe {
                ShellExecuteW(
                    hwnd,
                    wide("open").as_ptr(),
                    wide(target).as_ptr(),
                    null(),
                    null(),
                    1,
                );
            }
        } else {
            WIDGET.store(index, Ordering::Relaxed);
            if index == 3 || index == 4 {
                if let Ok(mut state) = TOOL_CLOCK
                    .get_or_init(|| Mutex::new((index, None, if index == 3 { 300 } else { 0 })))
                    .lock()
                {
                    *state = (index, None, if index == 3 { 300 } else { 0 });
                }
            }
        }
        unsafe {
            sync_tool_controls(hwnd);
            sync_process_control(hwnd);
        }
    } else if page == 3 && (52..84).contains(&y) {
        if x < 108 {
            WIDGET.store(255, Ordering::Relaxed);
        }
        unsafe {
            sync_tool_controls(hwnd);
        }
    } else if page == 3 && WIDGET.load(Ordering::Relaxed) == 5 && (148..182).contains(&y) {
        CONVERTER_MODE.store(
            if x < 150 {
                0
            } else if x < 285 {
                1
            } else {
                2
            },
            Ordering::Relaxed,
        );
    } else if page == 3
        && (224..264).contains(&y)
        && (90..325).contains(&x)
        && (3..=4).contains(&WIDGET.load(Ordering::Relaxed))
    {
        let tool = WIDGET.load(Ordering::Relaxed);
        let state =
            TOOL_CLOCK.get_or_init(|| Mutex::new((tool, None, if tool == 3 { 300 } else { 0 })));
        if let Ok(mut state) = state.lock() {
            if x >= 220 {
                state.1 = None;
                state.2 = if tool == 3 { 300 } else { 0 };
            } else if state.1.is_some() {
                state.2 = if tool == 3 {
                    state.2.saturating_sub(state.1.unwrap().elapsed().as_secs())
                } else {
                    state.2 + state.1.unwrap().elapsed().as_secs()
                };
                state.1 = None;
            } else {
                state.1 = Some(Instant::now());
            }
        }
    } else if page == 3
        && WIDGET.load(Ordering::Relaxed) == 1
        && (139..276).contains(&y)
        && (20..402).contains(&x)
    {
        let row = ((y - 139) / 36) as usize;
        let col = ((x - 20) / 98) as usize;
        if row < 4 && col < 4 && (x - 20) % 98 < 88 {
            let keys = [
                ["7", "8", "9", "÷"],
                ["4", "5", "6", "×"],
                ["1", "2", "3", "−"],
                ["C", "0", "=", "+"],
            ];
            calc_press(keys[row][col]);
        }
    } else if page == 3
        && WIDGET.load(Ordering::Relaxed) == 2
        && (98..132).contains(&y)
        && (286..402).contains(&x)
    {
        unsafe {
            request_weather(hwnd);
        }
    } else if page == 3
        && WIDGET.load(Ordering::Relaxed) == 2
        && (136..168).contains(&y)
        && (286..402).contains(&x)
    {
        unsafe {
            request_location_weather(hwnd);
        }
    } else if page == 5 && (175..213).contains(&y) {
        if (93..165).contains(&x) {
            media::send(media::Command::Previous);
        } else if (179..251).contains(&x) {
            media::send(media::Command::Toggle);
        } else if (265..337).contains(&x) {
            media::send(media::Command::Next);
        }
    }
    unsafe {
        sync_tool_controls(hwnd);
        sync_app_controls(hwnd);
        sync_process_control(hwnd);
        apply_layout(hwnd);
        InvalidateRect(hwnd, null(), 1);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    match message {
        WM_CREATE => {
            unsafe {
                NOTE_BRUSH.store(
                    CreateSolidBrush(rgb(24, 29, 39)) as isize,
                    Ordering::Relaxed,
                );
                apply_layout(hwnd);
                if PAGE.load(Ordering::Relaxed) == 3 {
                    sync_tool_controls(hwnd);
                }
                SetTimer(hwnd, 1, 100, null());
                SetTimer(hwnd, 2, 1000, null());
                let corner = DWMWCP_ROUND;
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &corner,
                    size_of::<i32>() as u32,
                );
            }
            0
        }
        WM_LBUTTONUP => {
            unsafe {
                handle_click(hwnd, l_param);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((w_param >> 16) as u16) as i16;
            match PAGE.load(Ordering::Relaxed) {
                2 if APP_PICKER.load(Ordering::Relaxed) => {
                    let count = visible_catalog_apps().len();
                    scroll_offset(&CATALOG_SCROLL, count.saturating_sub(6), delta);
                }
                2 => {
                    let count = visible_apps().len();
                    let rows = count.saturating_add(1) / 2;
                    scroll_offset(&LAUNCH_SCROLL, rows.saturating_sub(6), delta);
                }
                4 => {
                    let count = visible_processes().len();
                    scroll_offset(&PROCESS_SCROLL, count.saturating_sub(5), delta);
                }
                3 if WIDGET.load(Ordering::Relaxed) == 255 => {
                    scroll_offset(&TOOLS_SCROLL, 6, delta);
                }
                _ => return 0,
            }
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_COMMAND if (w_param & 0xFFFF) == 101 => {
            NOTE_DIRTY.store(true, Ordering::Relaxed);
            0
        }
        WM_COMMAND if (w_param & 0xFFFF) == 103 || (w_param & 0xFFFF) == 104 => {
            if (w_param & 0xFFFF) == 103 {
                LAUNCH_SCROLL.store(0, Ordering::Relaxed);
                CATALOG_SCROLL.store(0, Ordering::Relaxed);
            } else {
                PROCESS_SCROLL.store(0, Ordering::Relaxed);
            }
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_APP_WEATHER => {
            unsafe {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_TIMER if w_param == 1 => {
            unsafe {
                animate_toward_cursor(hwnd);
            }
            0
        }
        WM_TIMER => {
            let page = PAGE.load(Ordering::Relaxed);
            if page == 4 {
                processes::refresh();
            }
            if NOTE_DIRTY.load(Ordering::Relaxed) {
                unsafe {
                    save_notes();
                }
            }
            let redraw = match page {
                1 | 4 | 5 => true,
                3 => match WIDGET.load(Ordering::Relaxed) {
                    3 | 4 => TOOL_CLOCK
                        .get()
                        .and_then(|s| s.lock().ok().map(|s| s.1.is_some()))
                        .unwrap_or(false),
                    8 => true,
                    _ => false,
                },
                _ => false,
            };
            if redraw {
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = w_param as Hdc;
            let brush = NOTE_BRUSH.load(Ordering::Relaxed) as Hbrush;
            if !brush.is_null() {
                unsafe {
                    SetTextColor(hdc, rgb(226, 232, 243));
                    SetBkColor(hdc, rgb(24, 29, 39));
                }
            }
            brush as isize
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            unsafe {
                draw(hwnd);
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                save_notes();
                PostQuitMessage(0);
            }
            let brush = NOTE_BRUSH.swap(0, Ordering::Relaxed) as Hgdobj;
            if !brush.is_null() {
                unsafe {
                    DeleteObject(brush);
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, w_param, l_param) },
    }
}

fn main() {
    let accepted = settings::init();
    PAGE.store(if accepted { 1 } else { 6 }, Ordering::Relaxed);
    if accepted {
        media::start();
    }
    unsafe {
        SetProcessDPIAware();
    }
    let instance = unsafe { GetModuleHandleW(null()) };
    let class_name = wide("DroidIslandRustWindow");
    let title = wide("Droid Island");
    let cursor = unsafe { LoadCursorW(null_mut(), 32512usize as *const u16) };
    let class = WndClassW {
        style: 0,
        wnd_proc: Some(window_proc),
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: null_mut(),
        cursor,
        background: null_mut(),
        menu_name: null(),
        class_name: class_name.as_ptr(),
    };
    if unsafe { RegisterClassW(&class) } == 0 {
        return;
    }
    let (width, height) = base_dimensions();
    let screen_w = unsafe { GetSystemMetrics(0) };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            (screen_w - width) / 2,
            10,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    unsafe {
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
    }
    let mut message: Msg = unsafe { zeroed() };
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
