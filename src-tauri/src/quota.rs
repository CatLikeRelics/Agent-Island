use crate::{balance_history::decimal_units, model::*};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{fs::File, io::{Read, Seek, SeekFrom}, path::PathBuf, time::Duration};
pub const DEEPSEEK_AUTH_ERROR: &str = "DeepSeek API Key 无效或无权限，请重新配置";

pub(crate) fn codex_home(configured: &str) -> Option<PathBuf> {
    if !configured.trim().is_empty() { return Some(PathBuf::from(configured.trim())); }
    std::env::var_os("CODEX_HOME").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".codex")))
}

pub fn normalize_codex(limits: &Value, observed_at: String) -> Result<Snapshot, String> {
    let mut snapshot = Snapshot::empty("codex"); snapshot.periods.clear();
    for (name, window) in [("primary", &limits["primary"]), ("secondary", &limits["secondary"])] {
        let Some(used) = window.get("usedPercent").or_else(|| window.get("used_percent"))
            .and_then(Value::as_f64).filter(|value| value.is_finite()) else { continue };
        let duration = window.get("windowDurationMins").or_else(|| window.get("window_minutes")).and_then(Value::as_i64);
        let reset = window.get("resetsAt").or_else(|| window.get("resets_at")).and_then(Value::as_i64).and_then(|value| DateTime::<Utc>::from_timestamp(value, 0)).map(|value| value.to_rfc3339());
        let (key, label) = match duration { Some(10080) => ("week".to_string(), "本周".to_string()), Some(300) => ("fiveHour".to_string(), "5 小时".to_string()), Some(minutes) => (name.into(), format!("{minutes} 分钟")), None => (name.into(), "周期额度".into()) };
        snapshot.periods.push(Period { kind: "period".into(), key, label, remaining_percent: Some((100.0 - used).clamp(0.0, 100.0)), reset_at: reset });
    }
    if snapshot.periods.is_empty() { return Err("Codex 尚未返回周期额度，请确认已使用 ChatGPT 登录 Codex".into()); }
    let plan = limits.get("planType").or_else(|| limits.get("plan_type")).and_then(Value::as_str);
    snapshot.account_label = Some(match plan { Some(value) if !value.is_empty() => format!("Codex · {}", match value { "plus" => "Plus", "pro" => "Pro", "team" => "Team", "business" => "Business", "enterprise" => "Enterprise", "free" => "Free", _ => value }), _ => "Codex".into() });
    snapshot.observed_at = observed_at; snapshot.status = "ready".into(); Ok(snapshot)
}

pub(crate) fn local_codex(config: &AppConfig) -> Option<Snapshot> {
    let root = codex_home(&config.codex_home)?.join("sessions");
    let mut files: Vec<_> = walkdir::WalkDir::new(root).max_depth(5).into_iter().filter_map(Result::ok).filter(|entry| entry.file_type().is_file() && entry.path().extension().is_some_and(|ext| ext == "jsonl")).filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.into_path()))).collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().take(12) {
        let Ok(mut file) = File::open(path) else { continue };
        let Ok(metadata) = file.metadata() else { continue };
        let offset = metadata.len().saturating_sub(2 * 1024 * 1024);
        if file.seek(SeekFrom::Start(offset)).is_err() { continue; }
        let mut bytes = Vec::new();
        if file.take(2 * 1024 * 1024).read_to_end(&mut bytes).is_err() { continue; }
        let tail = String::from_utf8_lossy(&bytes);
        for line in tail.lines().rev() {
            if !line.contains("rate_limits") { continue; }
            let Ok(event) = serde_json::from_str::<Value>(line) else { continue; };
            if event["type"] != "event_msg" || event["payload"]["type"] != "token_count" { continue; }
            let Some(observed) = event["timestamp"].as_str() else { continue; };
            if let Ok(mut snapshot) = normalize_codex(&event["payload"]["rate_limits"], observed.into()) {
                snapshot.status = "stale".into(); snapshot.error = Some("Codex 主动查询暂不可用，显示最近的本地记录".into()); return Some(snapshot);
            }
        }
    }
    None
}

pub fn normalize_deepseek(value: &Value) -> Result<Snapshot, String> {
    let infos = value["balance_infos"].as_array().ok_or("DeepSeek 余额响应格式无效")?;
    let mut by_currency = std::collections::BTreeMap::new();
    for info in infos {
        let Some(currency) = info["currency"].as_str().filter(|code| code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_uppercase())) else { continue };
        let decimal = |field: &str| info[field].as_str().filter(|amount| decimal_units(amount).is_some()).map(str::to_owned);
        by_currency.entry(currency).and_modify(|balance| *balance = None).or_insert_with(|| Some(Balance {
            kind: "money".into(), currency: currency.into(), balance: Some(decimal("total_balance")?),
            granted_balance: decimal("granted_balance"), topped_up_balance: decimal("topped_up_balance"),
        }));
    }
    let balances: Vec<_> = by_currency.into_values().flatten().collect();
    if balances.is_empty() { return Err("DeepSeek 尚未返回余额信息".into()); }
    let mut snapshot = Snapshot::empty("deepseek");
    if balances.len() < infos.len() { snapshot.error = Some("DeepSeek 返回的部分币种余额无效".into()); }
    snapshot.balances = balances; snapshot.status = "ready".into(); snapshot.available = value["is_available"].as_bool(); Ok(snapshot)
}
pub fn fetch_deepseek(key: &str) -> Result<Snapshot, String> {
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|_| "无法创建余额请求")?;
    request_deepseek(&client, "https://api.deepseek.com/user/balance", key)
}
fn request_deepseek(client: &reqwest::blocking::Client, endpoint: &str, key: &str) -> Result<Snapshot, String> {
    let response = client.get(endpoint).bearer_auth(key).send().map_err(|_| "DeepSeek 连接失败，请检查网络后重试")?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 { return Err(DEEPSEEK_AUTH_ERROR.into()); }
    if status.as_u16() == 429 { return Err("DeepSeek 请求过于频繁，请稍后刷新".into()); }
    if !status.is_success() { return Err(format!("DeepSeek 服务暂不可用（HTTP {}）", status.as_u16())); }
    normalize_deepseek(&response.json::<Value>().map_err(|_| "无法解析 DeepSeek 余额响应")?)
}

#[cfg(test)] mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    #[test] fn percentages_are_remaining_and_resets_are_seconds() {
        let data = json!({"primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1794079018i64},"secondary":{"usedPercent":18,"windowDurationMins":10080},"planType":"plus"});
        let value = normalize_codex(&data, Utc::now().to_rfc3339()).unwrap();
        assert_eq!(value.periods[0].remaining_percent, Some(75.0)); assert_eq!(value.periods[1].remaining_percent, Some(82.0)); assert_eq!(value.periods[1].key, "week"); assert!(value.periods[0].reset_at.as_ref().unwrap().starts_with("2026-"));
    }
    #[test] fn local_schema_and_single_windows_work() {
        let value = normalize_codex(&json!({"primary":{"used_percent":120,"window_minutes":10080},"secondary":null}), "date".into()).unwrap();
        assert_eq!(value.periods.len(), 1); assert_eq!(value.periods[0].remaining_percent, Some(0.0));
    }
    #[test] fn empty_periods_are_not_successful_quota_observations() {
        assert!(normalize_codex(&json!({"primary":{"window_minutes":300},"secondary":null}), "date".into()).is_err());
    }
    #[test] fn money_remains_a_decimal_string() {
        let value = normalize_deepseek(&json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"128.50","granted_balance":"28.50","topped_up_balance":"100.00"}]})).unwrap();
        assert_eq!(value.balances[0].balance.as_deref(), Some("128.50")); assert!(value.periods.is_empty());
    }
    #[test] fn balance_request_uses_bearer_auth_and_decimal_response() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap(); let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap(); socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut bytes = [0; 4096]; let size = socket.read(&mut bytes).unwrap(); let request = String::from_utf8_lossy(&bytes[..size]);
            assert!(request.starts_with("GET /user/balance ")); assert!(request.to_ascii_lowercase().contains("authorization: bearer test-only-key"));
            let body = r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"0.03","granted_balance":"0.00","topped_up_balance":"0.03"}]}"#;
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        });
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(3)).build().unwrap();
        let snapshot = request_deepseek(&client, &format!("http://{address}/user/balance"), "test-only-key").unwrap();
        assert_eq!(snapshot.balances[0].balance.as_deref(), Some("0.03")); server.join().unwrap();
    }
}
