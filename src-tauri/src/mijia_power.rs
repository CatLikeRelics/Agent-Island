use crate::{config::AppState, secrets};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{env, ffi::OsString, fs, io, net::Ipv4Addr, process::Stdio, time::Duration};
use tauri::{path::BaseDirectory, AppHandle, Manager};
use tokio::{process::Command, sync::Mutex, time::timeout};
use zeroize::Zeroizing;

const ADAPTER: &str = include_str!("mijia_power.py");
const REQUEST_TIMEOUT: Duration = Duration::from_millis(4500);
const DIAGNOSTICS_TIMEOUT: Duration = Duration::from_secs(22);
const LOG_NAME: &str = "mijia-plug-diagnostics.json";
const UNAVAILABLE: &str = "无法读取插座功率，请检查局域网连接和设备 Token";
const TIMED_OUT: &str = "读取插座功率超时";
pub(crate) static POWER_READ: Mutex<()> = Mutex::const_new(());
const CREDENTIAL: &str = "mijia-plug";
const DEFAULT_NAME: &str = "米家智能插座 3";

#[derive(Serialize, Deserialize)]
struct PlugDevice {
    ip: Ipv4Addr,
    token: Zeroizing<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct PlugConfig {
    enabled: bool,
    name: String,
    device: Option<PlugDevice>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlugSummary {
    enabled: bool,
    name: String,
    ip: Option<Ipv4Addr>,
    token_configured: bool,
}

fn load_config() -> Result<PlugConfig, String> {
    let Some(raw) = secrets::get(CREDENTIAL)?.map(Zeroizing::new) else {
        return Ok(PlugConfig::default());
    };
    serde_json::from_str(&raw).map_err(|_| "插座配置格式无效".into())
}

fn parse_ip(ip: &str) -> Result<Ipv4Addr, String> {
    ip.trim().parse::<Ipv4Addr>().ok()
        .filter(|ip| !ip.is_unspecified() && !ip.is_broadcast() && !ip.is_multicast())
        .ok_or_else(|| "请填写插座的 IPv4 地址".into())
}

fn validate_token(token: Zeroizing<String>) -> Result<Zeroizing<String>, String> {
    if token.len() == 32 && token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(token)
    } else {
        Err("设备 Token 必须是 32 位十六进制字符".into())
    }
}

fn env_device() -> Result<PlugDevice, String> {
    let ip = parse_ip(&required_env("MIJIA_PLUG_IP")?)?;
    let token = validate_token(Zeroizing::new(required_env("MIJIA_PLUG_TOKEN")?))?;
    Ok(PlugDevice { ip, token })
}

fn summary(config: &PlugConfig) -> PlugSummary {
    let ip = config.device.as_ref().map(|device| device.ip)
        .or_else(|| env::var("MIJIA_PLUG_IP").ok().and_then(|ip| parse_ip(&ip).ok()));
    PlugSummary {
        enabled: config.enabled,
        name: if config.name.is_empty() { DEFAULT_NAME.into() } else { config.name.clone() },
        ip,
        token_configured: config.device.is_some() || env_device().is_ok(),
    }
}

pub fn configuration() -> PlugSummary {
    summary(&load_config().unwrap_or_default())
}

#[tauri::command]
pub fn mijia_power_configure(
    state: tauri::State<'_, AppState>,
    enabled: Option<bool>,
    name: Option<String>,
    ip: Option<String>,
    token: Option<String>,
) -> Result<PlugSummary, String> {
    // Serialize configuration writes with the application's other settings saves.
    let _guard = state.config.lock().map_err(|_| "配置不可用")?;
    let mut config = load_config()?;
    if let Some(enabled) = enabled {
        config.enabled = enabled;
    }
    if let Some(name) = name {
        let name = name.trim();
        if name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err("插座名称最多 40 个字符".into());
        }
        config.name = name.into();
    }
    if let Some(ip) = ip {
        let ip = parse_ip(&ip)?;
        let token = match token.map(Zeroizing::new).filter(|token| !token.trim().is_empty()) {
            Some(token) => validate_token(Zeroizing::new(token.trim().into()))?,
            None => config.device.take().or_else(|| env_device().ok())
                .filter(|device| device.ip == ip)
                .map(|device| device.token)
                .ok_or("为这个 IP 填写设备 Token")?,
        };
        config.device = Some(PlugDevice { ip, token });
    }
    let encoded = Zeroizing::new(serde_json::to_string(&config).map_err(|_| "无法编码插座配置")?);
    secrets::set(CREDENTIAL, &encoded)?;
    Ok(summary(&config))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerSample {
    power_w: f64,
    sampled_at: String,
    is_on: Option<bool>,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum AdapterReply {
    Reply { result: Value },
    DeviceError { code: Option<i64> },
    Timeout,
    Unavailable,
    MissingLibrary,
}

fn device_error(code: Option<i64>) -> String {
    match code {
        Some(code) => format!("插座返回错误码 {code}"),
        None => "插座拒绝了功率读取请求".into(),
    }
}

fn decode_reply(stdout: &[u8]) -> Result<Value, String> {
    match serde_json::from_slice(stdout).map_err(|_| "插座响应格式无效")? {
        AdapterReply::Reply { result } => Ok(result),
        AdapterReply::DeviceError { code } => Err(device_error(code)),
        AdapterReply::Timeout => Err(TIMED_OUT.into()),
        AdapterReply::Unavailable => Err(UNAVAILABLE.into()),
        AdapterReply::MissingLibrary => Err("所选 Python 未安装 python-miio".into()),
    }
}

fn find_property<'a>(properties: &'a Value, name: &str) -> Option<&'a Value> {
    properties.as_array()?.iter().find(|item| item["did"].as_str() == Some(name))
}

fn decode_power(properties: &Value) -> Result<f64, String> {
    let property = find_property(properties, "real_power").ok_or("插座未返回实时功率属性")?;
    let code = property["code"].as_i64().ok_or("插座功率响应缺少有效的状态码")?;
    if code != 0 {
        return Err(device_error(Some(code)));
    }
    property.get("value").ok_or("插座功率响应缺少 value")?.as_f64()
        .filter(|power| power.is_finite())
        .ok_or_else(|| "插座返回的功率不是有效数字".into())
}

fn decode_switch(properties: &Value) -> Option<bool> {
    let property = find_property(properties, "on")?;
    if property["code"].as_i64()? != 0 {
        return None;
    }
    property["value"].as_bool()
}

fn required_env(name: &str) -> Result<String, String> {
    let value = env::var(name).unwrap_or_default();
    if value.trim().is_empty() {
        return Err(format!("未配置 {name}"));
    }
    Ok(value.trim().into())
}

fn enabled_device() -> Result<PlugDevice, String> {
    let config = load_config()?;
    if !config.enabled {
        return Err("插座功率读取已关闭".into());
    }

    config.device.map_or_else(env_device, Ok)
}

fn python_executable(app: &AppHandle) -> OsString {
    if let Ok(path) = app.path().resolve("mijia-python/python.exe", BaseDirectory::Resource) {
        if path.is_file() {
            return path.into_os_string();
        }
    }
    env::var_os("MIJIA_PLUG_PYTHON").filter(|path| !path.is_empty())
        .unwrap_or_else(|| OsString::from(if cfg!(windows) { "python.exe" } else { "python3" }))
}

async fn read_adapter(app: &AppHandle, PlugDevice { ip, token }: PlugDevice, diagnostics: bool) -> Result<Value, String> {
    let mut command = Command::new(python_executable(app));
    command.args(["-I", "-B", "-c", ADAPTER])
        .env("MIJIA_PLUG_IP", ip.to_string())
        .env("MIJIA_PLUG_TOKEN", token.as_str())
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .kill_on_drop(true);
    let deadline = if diagnostics {
        command.arg("diagnostics");
        DIAGNOSTICS_TIMEOUT
    } else {
        REQUEST_TIMEOUT
    };
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let child = command.spawn().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => "未找到 Python，请安装或配置 MIJIA_PLUG_PYTHON",
        _ => "无法启动插座读取程序",
    })?;
    let output = timeout(deadline, child.wait_with_output()).await
        .map_err(|_| TIMED_OUT)?.map_err(|_| UNAVAILABLE)?;
    if !output.status.success() {
        return Err(UNAVAILABLE.into());
    }
    decode_reply(&output.stdout)
}

fn sampled_at() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[tauri::command]
pub async fn mijia_power_read(app: AppHandle) -> Result<PowerSample, String> {
    let _guard = POWER_READ.try_lock().map_err(|_| "插座正在读取，请稍候")?;
    let properties = read_adapter(&app, enabled_device()?, false).await?;
    let power_w = decode_power(&properties)?;
    Ok(PowerSample { power_w, sampled_at: sampled_at(), is_on: decode_switch(&properties) })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticSummary {
    path: String,
    available: usize,
    total: usize,
    error: Option<String>,
}

#[tauri::command]
pub async fn mijia_power_diagnostics(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<DiagnosticSummary, String> {
    let _guard = POWER_READ.lock().await;
    let captured = match enabled_device() {
        Ok(device) => read_adapter(&app, device, true).await.and_then(|value| {
            match value {
                Value::Array(rows) => Ok(rows),
                _ => Err("插座诊断响应格式无效".into()),
            }
        }),
        Err(error) => Err(error),
    };
    let (rows, error) = match captured {
        Ok(rows) => (rows, None),
        Err(error) => (vec![], Some(error)),
    };
    let total = rows.len();
    let available = rows.iter().filter(|item| item["status"] == "ok").count();
    let report = json!({
        "schemaVersion": 1, "model": "cuco.plug.v3",
        "appVersion": env!("CARGO_PKG_VERSION"), "sampledAt": sampled_at(),
        "error": error, "properties": rows,
    });
    let directory = state.path.parent().ok_or("找不到插座诊断日志目录")?;
    let path = directory.join(LOG_NAME);
    fs::create_dir_all(directory).map_err(|_| "无法创建插座诊断日志目录")?;
    let file = tempfile::NamedTempFile::new_in(directory).map_err(|_| "无法创建插座诊断日志")?;
    serde_json::to_writer_pretty(file.as_file(), &report).map_err(|_| "无法写入插座诊断日志")?;
    file.persist(&path).map_err(|_| "无法保存插座诊断日志")?;
    Ok(DiagnosticSummary { path: path.to_string_lossy().into_owned(), available, total, error })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn switch_preserves_false_and_leaves_invalid_results_unknown() {
        for on in [true, false] {
            assert_eq!(decode_switch(&json!([{"did": "on", "code": 0, "value": on}])), Some(on));
        }
        assert_eq!(decode_switch(&json!([{"did": "on", "code": -4001, "value": false}])), None);
        assert_eq!(decode_switch(&json!([{"did": "on", "code": 0, "value": "true"}])), None);
        assert_eq!(decode_switch(&json!([])), None);
    }

    #[test]
    fn mijia_commands_are_allowed_only_in_the_local_main_window() {
        use tauri::ipc::Origin;

        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let acl = context.runtime_authority_mut();
        let remote = Origin::Remote { url: "https://example.com".parse().unwrap() };
        for command in ["mijia_power_configure", "mijia_power_read", "mijia_power_diagnostics"] {
            assert!(acl.resolve_access(command, "main", "main", &Origin::Local).is_some(), "{command}");
            assert!(acl.resolve_access(command, "usage-stats", "usage-stats", &Origin::Local).is_none(), "{command}");
            assert!(acl.resolve_access(command, "main", "main", &remote).is_none(), "{command}");
        }
    }

    fn response(code: i64, value: Option<Value>) -> Value {
        let mut property = json!({"did": "real_power", "code": code});
        if let Some(value) = value {
            property["value"] = value;
        }
        json!([property])
    }

    #[test]
    fn reads_zero_and_fractional_watts_without_conversion() {
        for value in [0.0, 48.75] {
            assert_eq!(decode_power(&response(0, Some(json!(value)))).unwrap(), value);
        }
    }

    #[test]
    fn reports_property_errors_and_invalid_values() {
        assert_eq!(decode_power(&response(-4004, Some(json!(0)))).unwrap_err(), "插座返回错误码 -4004");
        assert!(decode_power(&response(0, None)).unwrap_err().contains("缺少 value"));
        for value in [json!("48"), json!(true), Value::Null] {
            assert!(decode_power(&response(0, Some(value))).unwrap_err().contains("有效数字"));
        }
        assert_eq!(decode_reply(br#"{"status":"timeout"}"#).unwrap_err(), TIMED_OUT);
    }
}
