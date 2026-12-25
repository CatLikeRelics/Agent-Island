use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};

pub(crate) const USAGE_HISTORY_DAYS: usize = 365;

pub(crate) fn first_usage_date(today: NaiveDate) -> NaiveDate {
    today.checked_sub_days(Days::new((USAGE_HISTORY_DAYS - 1) as u64)).unwrap_or(NaiveDate::MIN)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DockFontSettings { pub scale: u16, pub title_size: u8, pub body_size: u8, pub meta_size: u8, pub value_size: u8, pub balance_size: u8 }
impl Default for DockFontSettings {
    fn default() -> Self { Self { scale: 100, title_size: 14, body_size: 11, meta_size: 9, value_size: 18, balance_size: 26 } }
}
impl DockFontSettings {
    fn validate(&self) -> Result<(), String> {
        if !(100..=130).contains(&self.scale) || !(12..=22).contains(&self.title_size) || !(10..=18).contains(&self.body_size) || !(8..=14).contains(&self.meta_size) || !(14..=26).contains(&self.value_size) || !(20..=36).contains(&self.balance_size) { return Err("吸附面板字号无效".into()); }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UsageFontSettings {
    pub scale: u16,
    pub title_size: u8,
    pub body_size: u8,
    pub meta_size: u8,
}

impl Default for UsageFontSettings {
    fn default() -> Self {
        Self { scale: 100, title_size: 16, body_size: 13, meta_size: 11 }
    }
}

impl UsageFontSettings {
    fn validate(&self) -> Result<(), String> {
        if !(80..=160).contains(&self.scale)
            || !(12..=26).contains(&self.title_size)
            || !(10..=22).contains(&self.body_size)
            || !(9..=18).contains(&self.meta_size)
        {
            return Err("统计窗口字号无效".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DisplaySettings { pub scale: u16, pub title_size: u8, pub body_size: u8, pub meta_size: u8, pub mail_window: String, pub dock: DockFontSettings, pub usage: UsageFontSettings }
impl Default for DisplaySettings {
    fn default() -> Self { Self { scale: 100, title_size: 16, body_size: 13, meta_size: 11, mail_window: "standard".into(), dock: DockFontSettings::default(), usage: UsageFontSettings::default() } }
}
impl DisplaySettings {
    fn validate(&self) -> Result<(), String> {
        self.dock.validate()?;
        self.usage.validate()?;
        if !(100..=130).contains(&self.scale) || !(12..=24).contains(&self.title_size) || !(10..=20).contains(&self.body_size) || !(9..=16).contains(&self.meta_size) || !["compact", "standard", "spacious", "large"].contains(&self.mail_window.as_str()) { return Err("字号或窗口尺寸无效".into()); }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub display: DisplaySettings,
    pub theme: String,
    pub detail_trigger: String,
    pub refresh_seconds: u64,
    pub mail_refresh_seconds: u64,
    pub always_on_top: bool,
    pub auto_collapse: bool,
    pub autostart: bool,
    pub hide_in_fullscreen: bool,
    pub opacity: u8,
}
impl Default for Settings {
    fn default() -> Self { Self { theme: "glass".into(), detail_trigger: "hover".into(), refresh_seconds: 60, mail_refresh_seconds: 60, always_on_top: true, auto_collapse: true, autostart: false, hide_in_fullscreen: true, opacity: 94, display: DisplaySettings::default() } }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        self.display.validate()?;
        if !["glass", "dark", "light", "gradient"].contains(&self.theme.as_str()) || !["hover", "click"].contains(&self.detail_trigger.as_str()) || !(30..=3600).contains(&self.refresh_seconds) || !(30..=3600).contains(&self.mail_refresh_seconds) || !(65..=100).contains(&self.opacity) { return Err("设置参数无效".into()); }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Point { pub x: f64, pub y: f64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DockState { pub edge: String, pub anchor: Option<Point> }
impl Default for DockState { fn default() -> Self { Self { edge: "none".into(), anchor: None } } }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailAccount {
    pub id: String, pub name: String, pub email: String, pub host: String, pub port: u16,
    pub security: String, pub username: String, pub status: String,
}
impl MailAccount {
    pub fn same_identity(&self, other: &Self) -> bool {
        self.email.trim().eq_ignore_ascii_case(other.email.trim())
            && self.host.trim().trim_end_matches('.').eq_ignore_ascii_case(other.host.trim().trim_end_matches('.'))
            && self.login_name() == other.login_name()
    }

    fn login_name(&self) -> &str {
        if self.username.trim().is_empty() { self.email.trim() } else { self.username.trim() }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty() || self.id.len() > 80 || !self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || self.name.trim().is_empty() || self.name.chars().count() > 40 || !self.email.contains('@') || self.email.contains(['\r', '\n']) || self.host.is_empty() || self.host.len() > 255 || self.host.chars().any(|c| c.is_whitespace() || "/\\:".contains(c)) || self.port == 0 || !["TLS", "STARTTLS"].contains(&self.security.as_str()) || self.username.contains(['\r', '\n']) { return Err("请检查邮箱账号、服务器和端口".into()); }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailMessage {
    pub id: String, pub account_id: String, pub sender: String, pub sender_address: String,
    pub subject: String, pub text: String, pub received_at: String, pub read: bool,
    #[serde(skip_serializing_if = "Option::is_none")] pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub verification_text: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")] pub inline_images: std::collections::HashMap<String, String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Period { pub kind: String, pub key: String, pub label: String, pub remaining_percent: Option<f64>, #[serde(skip_serializing_if = "Option::is_none")] pub reset_at: Option<String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub kind: String, pub currency: String, pub balance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub granted_balance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub topped_up_balance: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub provider_id: String, pub periods: Vec<Period>, pub balances: Vec<Balance>, pub source: String,
    pub observed_at: String, pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")] pub available: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")] pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub account_label: Option<String>,
}
impl Snapshot {
    pub fn empty(provider: &str) -> Self {
        Self { provider_id: provider.into(), periods: if provider == "codex" { vec![Period { kind: "period".into(), key: "week".into(), label: "本周".into(), remaining_percent: None, reset_at: None }, Period { kind: "period".into(), key: "fiveHour".into(), label: "5 小时".into(), remaining_percent: None, reset_at: None }] } else { vec![] }, balances: if provider == "deepseek" { vec![Balance { kind: "money".into(), currency: "CNY".into(), balance: None, granted_balance: None, topped_up_balance: None }] } else { vec![] }, source: if provider == "codex" { "local".into() } else { "api".into() }, observed_at: chrono::Utc::now().to_rfc3339(), status: "error".into(), available: None, error: None, account_label: None }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub settings: Settings, pub dock: DockState, pub accounts: Vec<MailAccount>,
    pub codex_executable: String, pub codex_home: String, pub quota_cache: Vec<Snapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deepseek_history: Option<crate::balance_history::BalanceHistory>,
    pub peripherals: crate::peripherals::PeripheralPreferences,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_update_directory: Option<std::path::PathBuf>,
}

#[cfg(test)] mod polling_settings_tests {
    use super::*;
    #[test] fn old_config_gets_independent_mail_default() {
        let settings: Settings = serde_json::from_str(r#"{"refreshSeconds":300}"#).unwrap();
        assert_eq!(settings.refresh_seconds, 300); assert_eq!(settings.mail_refresh_seconds, 60);
        assert!(settings.validate().is_ok());
    }
    #[test] fn distinct_intervals_round_trip_and_reject_invalid_mail_frequency() {
        let mut settings = Settings { refresh_seconds: 600, mail_refresh_seconds: 30, ..Settings::default() };
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["refreshSeconds"], 600); assert_eq!(saved["mailRefreshSeconds"], 30);
        let loaded: Settings = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded.refresh_seconds, 600); assert_eq!(loaded.mail_refresh_seconds, 30);
        assert!(loaded.validate().is_ok());
        settings.mail_refresh_seconds = 0; assert!(settings.validate().is_err());
        settings.mail_refresh_seconds = 3601; assert!(settings.validate().is_err());
    }
}
