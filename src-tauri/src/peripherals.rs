use crate::{config::AppState, usage_stats::{perform_window_action, UsageResizeDirection, WindowAction}};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap, io::{BufRead, BufReader, Read}, path::{Path, PathBuf},
    process::{Child, Command, Stdio}, sync::{Arc, Mutex}, time::Duration,
};
use tauri::{path::BaseDirectory, AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, Window};

const LABEL: &str = "peripherals";

#[tauri::command]
pub async fn peripherals_open(app: AppHandle) -> Result<(), String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = (|| {
            if let Some(window) = handle.get_webview_window(LABEL) {
                window.unminimize()?;
                window.show()?;
                return window.set_focus();
            }
            WebviewWindowBuilder::new(&handle, LABEL, WebviewUrl::App("index.html?view=peripherals".into()))
                .title("Agent Island · 外设电量")
                .inner_size(680.0, 680.0)
                .min_inner_size(400.0, 430.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .center()
                .build()?;
            Ok(())
        })();
        let _ = send.send(result.map_err(|_| "无法打开外设电量窗口".to_string()));
    }).map_err(|_| "无法打开外设电量窗口")?;
    receive.await.map_err(|_| "无法打开外设电量窗口")?
}

fn require_peripheral_window(window: &Window) -> Result<(), String> {
    if window.label() == LABEL { Ok(()) } else { Err("此命令仅供外设电量窗口使用".into()) }
}

#[tauri::command]
pub async fn peripherals_window_action(window: Window, action: WindowAction, direction: Option<UsageResizeDirection>) -> Result<(), String> {
    require_peripheral_window(&window)?;
    if matches!(action, WindowAction::Close) {
        return window.destroy().map_err(|_| "无法关闭外设电量窗口".into());
    }
    perform_window_action(window, action, direction).await.map_err(|_| "无法操作外设电量窗口".into())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum BatteryStyle {
    #[default]
    Ring,
    Percentage,
    Segmented,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DisplayOptions {
    enabled: bool,
    monitor_id: Option<String>,
    gap: u8,
    style: BatteryStyle,
    color: String,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self { enabled: false, monitor_id: None, gap: 8, style: BatteryStyle::Ring, color: "#3A9960".into() }
    }
}

impl DisplayOptions {
    fn normalize(&mut self) -> Result<(), String> {
        if self.gap > 32 || self.monitor_id.as_ref().is_some_and(|id| !valid_id(id)) {
            return Err("显示屏幕或图标间距无效".into());
        }
        normalize_color(&mut self.color)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceOptions {
    name: Option<String>,
    visible: bool,
    color: Option<String>,
    model: String,
    connection: String,
    supported: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PeripheralPreferences {
    display: DisplayOptions,
    devices: BTreeMap<String, DeviceOptions>,
    device_aliases: BTreeMap<String, String>,
}

impl PeripheralPreferences {
    fn remember_aliases(&mut self, devices: &[Device]) -> bool {
        let mut changed = false;
        for device in devices.iter().filter(|device| valid_id(&device.id)) {
            let instances = device.instance_ids.iter().filter(|id| *id != &device.id && valid_id(id));
            if !self.devices.contains_key(&device.id) {
                if let Some(previous) = instances.clone()
                    .filter(|id| !self.device_aliases.contains_key(*id))
                    .find_map(|id| self.devices.get(id)).cloned()
                {
                    self.devices.insert(device.id.clone(), previous);
                    changed = true;
                }
            }
            for instance in instances {
                if self.device_aliases.get(instance) != Some(&device.id) {
                    self.device_aliases.insert(instance.clone(), device.id.clone());
                    changed = true;
                }
            }
        }
        changed
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    id: String,
    model: String,
    connection: String,
    status: String,
    supported: bool,
    percent: Option<u8>,
    charging: Option<bool>,
    sampled_at: Option<String>,
    receiver: String,
    battery_hint: Option<String>,
    #[serde(default)]
    stale: bool,
    #[serde(default)]
    instance_ids: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Monitor {
    id: String,
    name: String,
    primary: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    monitors: Vec<Monitor>,
    devices: Vec<Device>,
    active_monitor_id: Option<String>,
    taskbar_status: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeripheralState {
    theme: String,
    preferences: PeripheralPreferences,
    snapshot: Snapshot,
    error: Option<String>,
}

#[derive(Default)]
pub struct PeripheralWorker(Mutex<Option<Worker>>);

struct Worker {
    child: Child,
    snapshot: Arc<Mutex<Option<Snapshot>>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl PeripheralWorker {
    fn ensure(&self, app: &AppHandle, config: &Path) -> Result<Snapshot, String> {
        let mut slot = self.0.lock().map_err(|_| "外设读取模块不可用")?;
        if slot.as_mut().is_none_or(|worker| !matches!(worker.child.try_wait(), Ok(None))) {
            *slot = Some(Worker::start(app, config)?);
        }
        Ok(slot.as_ref().and_then(|worker| worker.snapshot.lock().ok()?.clone()).unwrap_or_default())
    }

    pub(crate) fn stop(&self) {
        if let Ok(mut slot) = self.0.lock() { *slot = None; }
    }
}

impl Worker {
    fn start(app: &AppHandle, config: &Path) -> Result<Self, String> {
        if !cfg!(windows) { return Err("外设电量需要 Windows".into()); }
        let path = helper_path(app).ok_or("找不到外设电量程序，请重新构建或安装应用")?;
        let mut command = Command::new(path);
        command.arg("--watch").arg(config).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let child = command.spawn().map_err(|_| "无法启动外设电量程序")?;
        let mut worker = Self { child, snapshot: Default::default() };
        let stdout = worker.child.stdout.take().ok_or("无法读取外设电量响应")?;
        let cache = worker.snapshot.clone();
        std::thread::Builder::new().name("peripheral-snapshots".into()).spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            loop {
                line.clear();
                if !matches!(reader.by_ref().take(256 * 1024).read_until(b'\n', &mut line), Ok(count) if count > 0)
                    || line.last() != Some(&b'\n')
                {
                    break;
                }
                if let (Ok(snapshot), Ok(mut latest)) = (serde_json::from_slice::<Snapshot>(&line), cache.lock()) {
                    *latest = Some(snapshot);
                }
            }
        }).map_err(|_| "无法读取外设电量响应")?;
        Ok(worker)
    }
}

fn helper_path(app: &AppHandle) -> Option<PathBuf> {
    const HELPER: &str = "csharp-helper/AgentIsland.CSharpHelper.exe";
    app.path().resolve(HELPER, BaseDirectory::Resource).ok().filter(|path| path.is_file())
        .or_else(|| std::env::current_exe().ok()?.parent().map(|dir| dir.join(HELPER)).filter(|path| path.is_file()))
        .or_else(|| {
            #[cfg(debug_assertions)]
            {
                let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.desktop-tools").join(HELPER);
                path.is_file().then_some(path)
            }
            #[cfg(not(debug_assertions))]
            None
        })
}

pub fn monitor_worker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let state = app.state::<AppState>();
            let enabled = state.config.lock().is_ok_and(|config| config.peripherals.display.enabled);
            if enabled {
                if let Ok(snapshot) = state.peripherals.ensure(&app, &state.path) {
                    let _ = remember_snapshot_aliases(&state, &snapshot);
                }
            } else if app.get_webview_window(LABEL).is_none() {
                state.peripherals.stop();
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn remember_snapshot_aliases(state: &AppState, snapshot: &Snapshot) -> Result<(), String> {
    if !snapshot.devices.iter().any(|device| !device.instance_ids.is_empty()) { return Ok(()); }
    let mut config = state.config.lock().map_err(|_| "设置不可用")?;
    let mut draft = config.clone();
    if draft.peripherals.remember_aliases(&snapshot.devices) {
        state.save(&draft)?;
        *config = draft;
    }
    Ok(())
}

#[tauri::command]
pub fn peripherals_state(app: AppHandle, window: Window, state: State<'_, AppState>) -> Result<PeripheralState, String> {
    require_peripheral_window(&window)?;
    let (mut snapshot, mut error) = match state.peripherals.ensure(&app, &state.path) {
        Ok(snapshot) => (snapshot, None),
        Err(error) => (Snapshot::default(), Some(error)),
    };
    if let Err(failure) = remember_snapshot_aliases(&state, &snapshot) { error = Some(failure); }
    let (preferences, theme) = {
        let config = state.config.lock().map_err(|_| "设置不可用")?;
        (config.peripherals.clone(), config.settings.theme.clone())
    };
    for (id, device) in &preferences.devices {
        if !preferences.device_aliases.contains_key(id) && !snapshot.devices.iter().any(|entry| entry.id == *id) {
            snapshot.devices.push(Device {
                id: id.clone(), model: device.model.clone(), connection: device.connection.clone(),
                supported: device.supported, status: "offline".into(), percent: None, charging: None,
                sampled_at: None, receiver: String::new(), battery_hint: None, stale: false, instance_ids: vec![],
            });
        }
    }
    Ok(PeripheralState { theme, preferences, snapshot, error })
}

#[tauri::command]
pub fn peripherals_display_save(window: Window, state: State<'_, AppState>, mut display: DisplayOptions) -> Result<DisplayOptions, String> {
    require_peripheral_window(&window)?;
    display.normalize()?;
    let mut config = state.config.lock().map_err(|_| "设置不可用")?;
    let mut draft = config.clone();
    draft.peripherals.display = display.clone();
    state.save(&draft)?;
    *config = draft;
    Ok(display)
}

#[tauri::command]
pub fn peripherals_device_save(
    app: AppHandle, window: Window, state: State<'_, AppState>, id: String,
    name: Option<String>, visible: bool, mut color: Option<String>,
) -> Result<DeviceOptions, String> {
    require_peripheral_window(&window)?;
    if !valid_id(&id) { return Err("外设标识无效".into()); }
    let name = normalize_name(name)?;
    if let Some(color) = &mut color { normalize_color(color)?; }
    let snapshot = state.peripherals.ensure(&app, &state.path).unwrap_or_default();
    remember_snapshot_aliases(&state, &snapshot)?;
    let mut config = state.config.lock().map_err(|_| "设置不可用")?;
    let id = config.peripherals.device_aliases.get(&id).cloned().unwrap_or(id);
    let mut entry = config.peripherals.devices.get(&id).cloned().or_else(|| {
        let device = snapshot.devices.into_iter().find(|device| device.id == id)?;
        Some(DeviceOptions { name: None, visible, color: None, model: device.model,
            connection: device.connection, supported: device.supported })
    }).ok_or("外设已断开，请重新连接后再编辑")?;
    entry.name = name;
    entry.visible = visible;
    entry.color = color;
    let mut draft = config.clone();
    draft.peripherals.devices.insert(id, entry.clone());
    state.save(&draft)?;
    *config = draft;
    Ok(entry)
}

fn normalize_color(color: &mut String) -> Result<(), String> {
    if color.len() != 7 || !color.starts_with('#') || !color[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("颜色需为 #RRGGBB 格式".into());
    }
    color.make_ascii_uppercase();
    Ok(())
}

fn normalize_name(name: Option<String>) -> Result<Option<String>, String> {
    let name = name.unwrap_or_default();
    let name = name.trim();
    if name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err("设备名称无效，最长 64 个字符".into());
    }
    Ok((!name.is_empty()).then(|| name.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::ipc::Origin;

    #[test]
    fn peripherals_have_a_separate_window_capability() {
        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let acl = context.runtime_authority_mut();
        let remote = Origin::Remote { url: "https://example.com".parse().unwrap() };
        let main = |command| acl.resolve_access(command, "main", "main", &Origin::Local).is_some();
        let peripheral = |command| acl.resolve_access(command, LABEL, LABEL, &Origin::Local).is_some();
        assert!(main("peripherals_open"));
        for command in ["peripherals_state", "peripherals_display_save", "peripherals_device_save", "peripherals_window_action"] {
            assert!(peripheral(command), "{command}");
            assert!(!main(command), "{command}");
            assert!(acl.resolve_access(command, LABEL, LABEL, &remote).is_none(), "{command}");
        }
        assert!(!peripheral("settings_save"));
    }

    #[test]
    fn legacy_defaults_and_same_model_names_round_trip() {
        let mut config: crate::model::AppConfig = serde_json::from_str(r#"{"settings":{"theme":"light"}}"#).unwrap();
        assert_eq!(config.peripherals.display, DisplayOptions::default());
        let first = "a".repeat(64);
        let second = "b".repeat(64);
        config.peripherals.display.monitor_id = Some(second.clone());
        config.peripherals.display.style = BatteryStyle::Segmented;
        config.peripherals.display.color = "#0ea5e9".into();
        config.peripherals.display.normalize().unwrap();
        for (id, name, color) in [(first.clone(), " 桌面鼠标 ", Some("#FF8200".into())), (second.clone(), "备用鼠标", None)] {
            config.peripherals.devices.insert(id, DeviceOptions {
                name: normalize_name(Some(name.into())).unwrap(), visible: true, color,
                model: "ATK A9 PRO MAX".into(), connection: "2.4G".into(), supported: true,
            });
        }
        let restored: crate::model::AppConfig = serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        assert_eq!(restored.peripherals.display.color, "#0EA5E9");
        assert_eq!(restored.peripherals.display.monitor_id.as_deref(), Some(second.as_str()));
        assert_eq!(restored.peripherals.devices[&first].name.as_deref(), Some("桌面鼠标"));
        assert_eq!(restored.peripherals.devices[&second].name.as_deref(), Some("备用鼠标"));
        assert_eq!(restored.peripherals.devices[&first].color.as_deref(), Some("#FF8200"));
        assert_eq!(restored.peripherals.devices[&second].color, None);
        let legacy: DeviceOptions = serde_json::from_str(r#"{"name":null,"visible":true,"model":"Mouse","connection":"USB","supported":true}"#).unwrap();
        assert_eq!(legacy.color, None);
        assert!(normalize_color(&mut "#123Z56".to_string()).is_err());
        assert_eq!(normalize_name(Some("  ".into())).unwrap(), None);
        assert!(normalize_name(Some("名称\n第二行".into())).is_err());
    }

    #[test]
    fn verified_connections_inherit_existing_preferences_once() {
        let cable_id = "a".repeat(64);
        let dongle_id = "b".repeat(64);
        let mouse_id = "c".repeat(64);
        let different_mouse = "d".repeat(64);
        let device = Device {
            id: mouse_id.clone(), model: "Razer Viper V2 Pro".into(), connection: "2.4G".into(),
            status: "online".into(), supported: true, percent: Some(82), charging: Some(false),
            sampled_at: None, receiver: "1532:00A6".into(), battery_hint: None, stale: false,
            instance_ids: vec![dongle_id.clone(), cable_id.clone()],
        };
        let mut preferences = PeripheralPreferences::default();
        preferences.devices.insert(cable_id.clone(), DeviceOptions { name: Some("鼠标".into()), visible: true,
            color: Some("#0EA5E9".into()), model: device.model.clone(), connection: "USB 有线".into(),
            supported: true });
        assert!(preferences.remember_aliases(std::slice::from_ref(&device)));
        assert_eq!(preferences.device_aliases[&cable_id], mouse_id);
        assert_eq!(preferences.device_aliases[&dongle_id], mouse_id);
        assert_eq!(preferences.devices[&mouse_id].color.as_deref(), Some("#0EA5E9"));
        assert!(!preferences.remember_aliases(std::slice::from_ref(&device)));
        let rebound = Device { id: different_mouse.clone(), instance_ids: vec![dongle_id.clone()], ..device };
        assert!(preferences.remember_aliases(&[rebound]));
        assert_eq!(preferences.device_aliases[&dongle_id], different_mouse);
        assert!(!preferences.devices.contains_key(&different_mouse));
    }
}
