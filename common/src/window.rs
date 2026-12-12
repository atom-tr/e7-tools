use anyhow::{bail, Context, Result};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetClientRect, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    IsIconic, IsWindow, IsWindowVisible, ShowWindow, SW_SHOWNOACTIVATE,
};

pub const RECOGNIZED_TITLES: &[&str] = &[
    "Epic Seven",
    "BlueStacks App Player",
    "LDPlayer",
    "MuMu Player 12",
    "에픽세븐",
    "Google Play Games on PC Emulator",
];

pub fn enable_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: HWND,
    pub title: String,
    pub class: String,
}

pub fn window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

pub fn window_class(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let n = GetClassNameW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

pub fn list_windows() -> Vec<WindowInfo> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(lparam.0 as *mut Vec<WindowInfo>);
            if IsWindowVisible(hwnd).as_bool() {
                let title = window_title(hwnd);
                if !title.is_empty() {
                    out.push(WindowInfo { hwnd, title, class: window_class(hwnd) });
                }
            }
            BOOL(1)
        }
    }
    let mut out: Vec<WindowInfo> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

pub fn is_google_play_title(title: &str) -> bool {
    for prefix in ["Epic Seven - ", "에픽세븐 - "] {
        if let Some(rest) = title.strip_prefix(prefix) {
            return !rest.is_empty() && rest.chars().all(|c| c.is_alphanumeric() || c == '_');
        }
    }
    false
}

pub fn is_recognized(title: &str) -> bool {
    RECOGNIZED_TITLES.contains(&title) || is_google_play_title(title)
}

pub fn find_target(title: Option<&str>) -> Result<WindowInfo> {
    let windows = list_windows();
    if let Some(t) = title {
        return windows
            .into_iter()
            .find(|w| w.title == t)
            .with_context(|| format!("no visible window titled exactly \"{t}\" (run `windows` to list titles)"));
    }
    let mut sorted: Vec<&str> = RECOGNIZED_TITLES.to_vec();
    sorted.sort();
    for t in sorted {
        if let Some(w) = windows.iter().find(|w| w.title == t) {
            return Ok(w.clone());
        }
    }
    if let Some(w) = windows.iter().find(|w| is_google_play_title(&w.title)) {
        return Ok(w.clone());
    }
    bail!("no emulator window found automatically; pass --title (run `windows` to list titles)")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

pub fn window_rect(hwnd: HWND) -> Result<ScreenRect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.context("GetWindowRect failed")?;
    Ok(ScreenRect { left: r.left, top: r.top, width: r.right - r.left, height: r.bottom - r.top })
}

pub fn client_rect_on_screen(hwnd: HWND) -> Result<ScreenRect> {
    let mut r = RECT::default();
    unsafe { GetClientRect(hwnd, &mut r) }.context("GetClientRect failed")?;
    let mut p = POINT { x: 0, y: 0 };
    if !unsafe { ClientToScreen(hwnd, &mut p) }.as_bool() {
        bail!("ClientToScreen failed");
    }
    Ok(ScreenRect { left: p.x, top: p.y, width: r.right, height: r.bottom })
}

pub fn find_game_surface(top: HWND, class_override: Option<&str>) -> Result<HWND> {
    struct Ctx<'a> {
        best: Option<(HWND, i64)>,
        class_override: Option<&'a str>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut Ctx);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            if let Some(cls) = ctx.class_override {
                if window_class(hwnd) != cls {
                    return BOOL(1);
                }
            }
            let mut r = RECT::default();
            if GetClientRect(hwnd, &mut r).is_ok() {
                let area = (r.right as i64) * (r.bottom as i64);
                if area > 0 && ctx.best.is_none_or(|(_, a)| area > a) {
                    ctx.best = Some((hwnd, area));
                }
            }
            BOOL(1)
        }
    }

    let mut ctx = Ctx { best: None, class_override };
    unsafe {
        let _ = EnumChildWindows(top, Some(cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    let top_client = client_rect_on_screen(top)?;
    let top_area = top_client.width as i64 * top_client.height as i64;

    match (ctx.best, class_override) {
        (Some((h, _)), Some(_)) => Ok(h),
        (None, Some(cls)) => bail!("no visible child window with class \"{cls}\""),
        (Some((h, area)), None) if area * 2 >= top_area => Ok(h),
        _ => Ok(top),
    }
}

pub fn is_elevated() -> bool {
    use windows::Win32::System::Threading::GetCurrentProcess;
    token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false)
}

pub fn runs_elevated(hwnd: HWND) -> Option<bool> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(process) => {
            let elevated = token_elevated(process);
            unsafe {
                let _ = CloseHandle(process);
            }
            elevated
        }
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => Some(true),
        Err(_) => None,
    }
}

fn token_elevated(process: windows::Win32::Foundation::HANDLE) -> Option<bool> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::OpenProcessToken;
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.is_err() {
        return Some(true);
    }
    let mut info = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut info as *mut TOKEN_ELEVATION as *mut _),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    };
    unsafe {
        let _ = CloseHandle(token);
    }
    ok.ok().map(|_| info.TokenIsElevated != 0)
}

pub fn is_alive(hwnd: HWND) -> bool {
    unsafe { IsWindow(hwnd).as_bool() }
}

pub fn restore_if_minimized(hwnd: HWND) -> bool {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            return true;
        }
    }
    false
}
