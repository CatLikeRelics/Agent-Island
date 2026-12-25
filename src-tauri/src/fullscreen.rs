#[cfg(windows)]
use std::{sync::Mutex, time::{Duration, Instant}};

type Rect = [i32; 4];

fn covers_monitor(window: Rect, monitor: Rect) -> bool {
    window[0] <= monitor[0] + 1 && window[1] <= monitor[1] + 1 && window[2] >= monitor[2] - 1 && window[3] >= monitor[3] - 1
}

struct WindowState {
    bounds: Rect,
    on_monitor: bool,
    visible: bool,
    minimized: bool,
    cloaked: bool,
    ignored: bool,
    has_caption: bool,
    exclusive_fullscreen: bool,
}

impl WindowState {
    // The first eligible window in Z order decides for this monitor. Windows on
    // another monitor, including the global foreground window, do not decide.
    fn fullscreen(&self, monitor: Rect) -> Option<bool> {
        if !self.visible || self.minimized || self.cloaked || self.ignored { return None; }
        let covers = covers_monitor(self.bounds, monitor);
        if !self.on_monitor && !covers { return None; }
        Some(covers && (!self.has_caption || self.exclusive_fullscreen))
    }
}

#[cfg(windows)]
pub unsafe fn monitor_fullscreen(own: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{ClientToScreen, GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL},
        },
        UI::{
            Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN},
            WindowsAndMessaging::{EnumWindows, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT},
        },
    };

    // Pointer polling runs every 50 ms; window enumeration only needs four reads
    // per second. Keep the result while hidden, and invalidate it on screen moves.
    static CACHE: Mutex<Option<(isize, Instant, bool)>> = Mutex::new(None);
    let foreground = GetForegroundWindow();
    // An explicit click on our settings/reader must remain usable over a game.
    // Otherwise focus has no bearing on which monitor we inspect.
    if foreground == own { return false; }
    let target = MonitorFromWindow(own, MONITOR_DEFAULTTONEAREST);
    if target.is_null() { return false; }
    let mut cache = CACHE.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((monitor, checked, result)) = *cache {
        if monitor == target as isize && checked.elapsed() < Duration::from_millis(250) { return result; }
    }
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(target, &mut info) == 0 { return false; }
    let mut notification_state = 0;
    let exclusive = SHQueryUserNotificationState(&mut notification_state) == 0 && notification_state == QUNS_RUNNING_D3D_FULL_SCREEN;
    struct Scan { own: HWND, target: HMONITOR, monitor: Rect, foreground: HWND, exclusive: bool, result: bool }
    unsafe extern "system" fn visit(window: HWND, parameter: LPARAM) -> i32 {
        let scan = &mut *(parameter as *mut Scan);
        if window == scan.own || IsWindowVisible(window) == 0 || IsIconic(window) != 0 { return 1; }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&mut cloaked as *mut u32).cast(), std::mem::size_of::<u32>() as u32) == 0 && cloaked != 0 { return 1; }
        let mut class = [0u16; 80];
        let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&String::from_utf16_lossy(&class[..length.max(0) as usize]).as_str()) { return 1; }
        let extended = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        if extended & WS_EX_TOOLWINDOW != 0 || extended & (WS_EX_LAYERED | WS_EX_TRANSPARENT) == (WS_EX_LAYERED | WS_EX_TRANSPARENT) { return 1; }
        let mut bounds: RECT = std::mem::zeroed();
        if GetWindowRect(window, &mut bounds) == 0 || bounds.right <= bounds.left || bounds.bottom <= bounds.top { return 1; }
        let bounds = [bounds.left, bounds.top, bounds.right, bounds.bottom];
        let on_monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONULL) == scan.target;
        if !on_monitor && !covers_monitor(bounds, scan.monitor) { return 1; }
        let has_caption = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION != 0;
        // Some games retain WS_CAPTION. A client area filling the monitor still
        // identifies those games after focus moves to another display.
        let mut client: RECT = std::mem::zeroed();
        let mut origin = POINT { x: 0, y: 0 };
        let client_covers = has_caption && GetClientRect(window, &mut client) != 0 && ClientToScreen(window, &mut origin) != 0
            && covers_monitor([origin.x, origin.y, origin.x + client.right, origin.y + client.bottom], scan.monitor);
        let candidate = WindowState { bounds, on_monitor, visible: true, minimized: false, cloaked: false, ignored: false, has_caption, exclusive_fullscreen: client_covers || (scan.exclusive && window == scan.foreground) };
        if let Some(fullscreen) = candidate.fullscreen(scan.monitor) { scan.result = fullscreen; return 0; }
        1
    }
    let area = info.rcMonitor;
    let mut scan = Scan { own, target, monitor: [area.left, area.top, area.right, area.bottom], foreground, exclusive, result: false };
    EnumWindows(Some(visit), (&mut scan as *mut Scan) as LPARAM);
    *cache = Some((target as isize, Instant::now(), scan.result));
    scan.result
}

#[cfg(test)]
mod tests {
    use super::*;
    const PRIMARY: Rect = [0, 0, 1920, 1080];
    const SECONDARY: Rect = [-2560, -240, 0, 1200];
    fn window(bounds: Rect, on_monitor: bool) -> WindowState {
        WindowState { bounds, on_monitor, visible: true, minimized: false, cloaked: false, ignored: false, has_caption: false, exclusive_fullscreen: false }
    }
    fn scan(monitor: Rect, windows: Vec<WindowState>) -> bool { windows.iter().find_map(|window| window.fullscreen(monitor)).unwrap_or(false) }
    #[test] fn fullscreen_remains_hidden_when_focus_moves_to_another_monitor() {
        assert!(scan(PRIMARY, vec![window([-2300, 0, -500, 1000], false), window(PRIMARY, true)]));
        assert!(scan(SECONDARY, vec![window([100, 100, 1400, 900], false), window(SECONDARY, true)]));
    }
    #[test] fn fullscreen_on_other_monitor_does_not_hide_this_monitor() {
        assert!(!scan(PRIMARY, vec![window(SECONDARY, false), window([100, 100, 1400, 900], true)]));
        assert!(!scan(PRIMARY, vec![window(SECONDARY, false)]));
    }
    #[test] fn normal_window_above_fullscreen_on_same_monitor_restores_island() {
        assert!(!scan(PRIMARY, vec![window([100, 100, 1400, 900], true), window(PRIMARY, true)]));
    }
    #[test] fn hidden_minimized_cloaked_and_ignored_windows_do_not_hide_or_block() {
        for excluded in 0..4 {
            let mut candidate = window(PRIMARY, true);
            match excluded { 0 => candidate.visible = false, 1 => candidate.minimized = true, 2 => candidate.cloaked = true, _ => candidate.ignored = true }
            assert!(!scan(PRIMARY, vec![candidate]));
            let mut overlay = window([10, 10, 100, 100], true);
            match excluded { 0 => overlay.visible = false, 1 => overlay.minimized = true, 2 => overlay.cloaked = true, _ => overlay.ignored = true }
            assert!(scan(PRIMARY, vec![overlay, window(PRIMARY, true)]));
        }
    }
    #[test] fn maximized_captioned_and_work_area_windows_are_not_fullscreen() {
        let mut maximized = window([-8, -8, 1928, 1088], true); maximized.has_caption = true;
        assert!(!scan(PRIMARY, vec![maximized]));
        assert!(!scan(PRIMARY, vec![window([0, 0, 1920, 1040], true)]));
    }
    #[test] fn captioned_game_with_fullscreen_client_area_is_detected_without_focus() {
        let mut game = window(PRIMARY, true); game.has_caption = true; game.exclusive_fullscreen = true;
        assert!(scan(PRIMARY, vec![window(SECONDARY, false), game]));
    }
    #[test] fn spanning_fullscreen_and_one_pixel_tolerance_support_negative_coordinates() {
        assert!(scan(SECONDARY, vec![window([-2561, -241, 1, 1201], true)]));
        assert!(scan(PRIMARY, vec![window([-2560, -240, 1920, 1200], false)]));
        assert!(!scan(SECONDARY, vec![window([-2300, -100, -10, 1100], true)]));
    }
    #[test] fn only_partial_overlap_from_another_monitor_is_ignored() {
        assert!(scan(PRIMARY, vec![window([-2500, 0, 20, 900], false), window(PRIMARY, true)]));
    }
    #[test] fn exiting_fullscreen_restores_without_requiring_focus() {
        assert!(scan(PRIMARY, vec![window(SECONDARY, false), window(PRIMARY, true)]));
        assert!(!scan(PRIMARY, vec![window(SECONDARY, false), window([200, 200, 1700, 900], true)]));
        assert!(!scan(PRIMARY, vec![]));
    }
}
