mod miio;

use crate::{config::AppState, secrets};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{env, fs, net::{Ipv4Addr, SocketAddrV4}, time::Duration};
use tokio::sync::Mutex;
use zeroize::Zeroizing;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
const DIAGNOSTICS_REQUEST_TIMEOUT: Duration = Duration::from_millis(800);
const LOG_NAME: &str = "mijia-plug-diagnostics.json";
const UNAVAILABLE: &str = "无法读取插座功率，请检查局域网连接和设备 Token";
const TIMED_OUT: &str = "读取插座功率超时";
pub(crate) static POWER_READ: Mutex<()> = Mutex::const_new(());
const CREDENTIAL: &str = "mijia-plug";
const DEFAULT_NAME: &str = "米家智能插座 3";

// Union of readable properties from the v1 and v2 cuco.plug.v3 specifications.
const DIAGNOSTIC_PROPERTIES: &[(u8, &[&str])] = &[
    (11, &["energy_counter", "real_power"]),
    (1, &["manufacturer", "model", "device_id", "firmware", "serial_number"]),
    (2, &["on", "power_on_state", "fault"]),
    (3, &["", "indicator_mode", "indicator_start", "indicator_end"]),
    (4, &["charge_protection", "charge_power", "charge_duration"]),
    (5, &["cycle_enabled", "cycle_settings"]),
    (7, &["physical_lock"]),
    (8, &["countdown_enabled", "countdown_duration", "countdown_remaining"]),
    (9, &["power_limit_enabled", "power_limit_w"]),
    (10, &["overuse_alert", "daily_alert_threshold", "monthly_alert_threshold"]),
    (12, &["switch_count", "temperature"]),
    (13, &["indicator"]),
    (14, &["charge_power_extended", "charge_duration_extended"]),
    (15, &["power_limit_extended_w"]),
];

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

fn device_error(code: Option<i64>) -> String {
    match code {
        Some(code) => format!("插座返回错误码 {code}"),
        None => "插座拒绝了功率读取请求".into(),
    }
}

fn read_error(error: miio::Error) -> String {
    match error {
        miio::Error::Device(code) => device_error(code),
        miio::Error::Timeout => TIMED_OUT.into(),
        miio::Error::Unavailable => UNAVAILABLE.into(),
        miio::Error::InvalidResponse => "插座响应格式无效".into(),
        miio::Error::InvalidToken => "插座响应校验失败，请检查设备 Token".into(),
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

impl PlugDevice {
    async fn connect(&self) -> Result<miio::Client, String> {
        miio::Client::connect(SocketAddrV4::new(self.ip, miio::PORT), &self.token, REQUEST_TIMEOUT)
            .await.map_err(read_error)
    }
}

fn sampled_at() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[tauri::command]
pub async fn mijia_power_read() -> Result<PowerSample, String> {
    let _guard = POWER_READ.try_lock().map_err(|_| "插座正在读取，请稍候")?;
    let device = enabled_device()?;
    let mut client = device.connect().await?;
    let properties = client.properties(&[
        json!({"did": "real_power", "siid": 11, "piid": 2}),
        json!({"did": "on", "siid": 2, "piid": 1}),
    ], REQUEST_TIMEOUT).await.map_err(read_error)?;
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

fn diagnostic_value(row: &mut Value, response: Option<&Value>, token: &str) -> &'static str {
    let Some(response) = response else { return "missing" };
    let Some(code) = response["code"].as_i64() else { return "invalid_code" };
    row["code"] = json!(code);
    if code != 0 {
        return "device_error";
    }
    let Some(value) = response.get("value") else { return "missing_value" };
    let name = row["did"].as_str().unwrap_or_default();
    if matches!(name, "device_id" | "serial_number" | "cycle_settings") {
        return "redacted";
    }
    let valid = match value {
        Value::String(value) => {
            if !matches!(name, "manufacturer" | "model" | "firmware")
                || value.to_ascii_lowercase().contains(token)
                || !matches!(value.len(), 1..=64)
                || !value.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._ -".contains(&byte))
            {
                return "redacted";
            }
            true
        }
        Value::Bool(_) => true,
        Value::Number(number) if number.is_f64() => number.as_f64().is_some_and(f64::is_finite),
        Value::Number(number) => number.as_i64().is_some_and(|value| value.unsigned_abs() < (1 << 53)),
        _ => false,
    };
    if !valid {
        return "invalid_value";
    }
    row["value"] = value.clone();
    "ok"
}

async fn collect_diagnostics(device: &PlugDevice) -> Result<Vec<Value>, String> {
    let mut client = device.connect().await?;
    let token = Zeroizing::new(device.token.to_ascii_lowercase());
    let mut rows = Vec::new();
    for &(siid, names) in DIAGNOSTIC_PROPERTIES {
        let requests: Vec<_> = names.iter().enumerate()
            .filter(|(_, name)| !name.is_empty())
            .map(|(index, name)| json!({"did": name, "siid": siid, "piid": index + 1}))
            .collect();
        let result = client.properties(&requests, DIAGNOSTICS_REQUEST_TIMEOUT).await;
        for mut row in requests {
            let status = match &result {
                Ok(response) if response.is_array() => {
                    let property = find_property(response, row["did"].as_str().unwrap_or_default());
                    diagnostic_value(&mut row, property, &token)
                }
                Ok(_) | Err(miio::Error::InvalidResponse) => "invalid_response",
                Err(miio::Error::Device(code)) => {
                    row["code"] = json!(code);
                    "device_error"
                }
                Err(miio::Error::Timeout) => "timeout",
                Err(_) => "unavailable",
            };
            row["status"] = json!(status);
            rows.push(row);
        }
    }
    Ok(rows)
}

#[tauri::command]
pub async fn mijia_power_diagnostics(state: tauri::State<'_, AppState>) -> Result<DiagnosticSummary, String> {
    let _guard = POWER_READ.lock().await;
    let captured = match enabled_device() {
        Ok(device) => collect_diagnostics(&device).await,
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
        assert_eq!(read_error(miio::Error::Timeout), TIMED_OUT);
    }

    #[test]
    fn diagnostics_keep_sensor_values_and_redact_identifiers() {
        let token = "000102030405060708090a0b0c0d0e0f";
        let mut power = json!({"did": "real_power"});
        assert_eq!(diagnostic_value(&mut power, Some(&json!({"code": 0, "value": 0})), token), "ok");
        assert_eq!(power["value"], 0);

        for (name, value) in [("serial_number", json!(123)), ("model", json!(token.to_uppercase()))] {
            let mut row = json!({"did": name});
            assert_eq!(diagnostic_value(&mut row, Some(&json!({"code": 0, "value": value})), token), "redacted");
            assert!(row.get("value").is_none());
        }
    }
}
