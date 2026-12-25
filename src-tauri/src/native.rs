use serde::Serialize;
use tauri::{Emitter, Manager};
use tauri::menu::ContextMenu;
use crate::config::AppState;
use std::sync::atomic::Ordering;

pub(crate) fn main_owned_window<'a>(
    app: &'a tauri::AppHandle,
    label: &str,
    url: tauri::WebviewUrl,
) -> tauri::Result<tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle>> {
    let builder = tauri::WebviewWindowBuilder::new(app, label, url).focused(true);
    #[cfg(windows)]
    if let Some(main) = app.get_webview_window("main") {
        return builder.owner(&main);
    }
    Ok(builder)
}

#[derive(Serialize)] #[serde(rename_all = "camelCase")]
pub struct Pointer { pub x: i32, pub y: i32, pub down: bool, pub window_x: i32, pub window_y: i32, pub scale: f64, pub fullscreen: bool }
#[tauri::command]
pub fn native_pointer(window: tauri::WebviewWindow) -> Result<Pointer, String> {
    let position = window.outer_position().map_err(|_| "无法获取窗口位置")?;
    let scale = window.scale_factor().unwrap_or(1.0);
    #[cfg(windows)] unsafe {
        use windows_sys::Win32::{Foundation::POINT, UI::{WindowsAndMessaging::GetCursorPos, Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON}}};
        let mut point = POINT { x: 0, y: 0 }; GetCursorPos(&mut point);
        let fullscreen = window.hwnd().ok().is_some_and(|hwnd| crate::fullscreen::monitor_fullscreen(hwnd.0 as _));
        Ok(Pointer { x: point.x, y: point.y, down: GetAsyncKeyState(VK_LBUTTON as i32) < 0, window_x: position.x, window_y: position.y, scale, fullscreen })
    }
    #[cfg(not(windows))] { Ok(Pointer { x: 0, y: 0, down: false, window_x: position.x, window_y: position.y, scale, fullscreen: false }) }
}
#[tauri::command]
pub fn native_auto_hide(window: tauri::WebviewWindow, state: tauri::State<AppState>, hide: bool) -> Result<(), String> {
    if hide {
        if window.is_visible().unwrap_or(false) { window.hide().map_err(|_| "无法隐藏全屏窗口上的灵动窗")?; state.fullscreen_hidden.store(true, Ordering::Relaxed); }
    } else if state.fullscreen_hidden.swap(false, Ordering::Relaxed) { window.show().map_err(|_| "无法恢复灵动窗")?; }
    Ok(())
}
#[tauri::command]
pub fn native_bounds(window: tauri::WebviewWindow, x: i32, y: i32, width: f64, height: f64) -> Result<(), String> {
    if !width.is_finite() || !height.is_finite() || !(1.0..=8192.0).contains(&width) || !(1.0..=8192.0).contains(&height) || x.abs() > 100_000 || y.abs() > 100_000 { return Err("窗口坐标无效".into()); }
    window.set_size(tauri::LogicalSize::new(width, height)).map_err(|_| "无法调整窗口大小")?;
    window.set_position(tauri::PhysicalPosition::new(x, y)).map_err(|_| "无法移动窗口")?;
    Ok(())
}
#[tauri::command]
pub fn native_cursor_events(window: tauri::WebviewWindow, ignore: bool) -> Result<(), String> { window.set_ignore_cursor_events(ignore).map_err(|_| "无法更新鼠标穿透".into()) }
#[tauri::command]
pub fn native_show(window: tauri::WebviewWindow) -> Result<(), String> { window.show().map_err(|_| "无法显示窗口".into()) }

#[tauri::command]
pub fn native_mail_mode(window: tauri::WebviewWindow, enabled: bool, min_width: f64, min_height: f64) -> Result<(), String> {
    if !min_width.is_finite() || !min_height.is_finite() || !(100.0..=1200.0).contains(&min_width) || !(100.0..=900.0).contains(&min_height) { return Err("邮件窗口最小尺寸无效".into()); }
    if !enabled { window.set_fullscreen(false).map_err(|_| "无法退出邮件全屏")?; window.unmaximize().map_err(|_| "无法还原邮件窗口")?; }
    if enabled { window.set_min_size(Some(tauri::LogicalSize::new(min_width, min_height))).map_err(|_| "无法设置最小窗口尺寸")?; }
    else { window.set_min_size(None::<tauri::LogicalSize<f64>>).map_err(|_| "无法恢复窗口尺寸")?; }
    window.set_resizable(enabled).map_err(|_| "无法切换窗口缩放")?;
    let _ = window.set_shadow(false);
    Ok(())
}

pub fn show(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") { let _ = window.set_ignore_cursor_events(false); let _ = window.show(); let _ = window.unminimize(); let _ = window.set_focus(); }
}
pub fn action(app: &tauri::AppHandle, id: &str) {
    match id {
        "quit" => app.exit(0),
        "peripherals" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { let _ = crate::peripherals::peripherals_open(app).await; });
        },
        "hide" => { if let Some(state) = app.try_state::<AppState>() { state.fullscreen_hidden.store(false, Ordering::Relaxed); } if let Some(window) = app.get_webview_window("main") { let _ = window.hide(); } },
        other => { show(app); let _ = app.emit("native-action", other); }
    }
}
pub fn menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    let show = MenuItem::with_id(app, "show", "显示灵动窗", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "刷新额度与邮件", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let peripherals = MenuItem::with_id(app, "peripherals", "外设电量", true, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset", "恢复窗口位置", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", "隐藏到托盘", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&show, &refresh, &peripherals, &settings, &reset, &hide, &separator, &quit])
}
#[tauri::command]
pub fn native_context_menu(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Result<(), String> {
    menu(&app).and_then(|menu| menu.popup(window.as_ref().window().clone())).map_err(|_| "无法打开菜单".into())
}
