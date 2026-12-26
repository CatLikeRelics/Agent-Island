use crate::model::*;
use std::{collections::{HashSet, HashMap}, fs, path::PathBuf, sync::{Arc, Mutex, atomic::AtomicBool}};

pub struct AppState {
    pub config: Mutex<AppConfig>, pub path: PathBuf,
    pub memos: crate::memos::MemoStore,
    pub peripherals: crate::peripherals::PeripheralWorker,
    pub quota_lock: tokio::sync::Mutex<()>, pub mail_lock: tokio::sync::Mutex<()>,
    pub messages: Mutex<Vec<MailMessage>>,
    pub deepseek_auth_failed: Mutex<Option<String>>, pub mail_auth_failed: Mutex<HashSet<String>>,
    pub recent_quota: Mutex<Option<crate::quota_refresh::RecentRefresh>>,
    pub fullscreen_hidden: AtomicBool,
    pub codex: crate::codex::Locator,
    pub backup: crate::backup::Sessions,
    pub update_install: tokio::sync::Mutex<bool>,
    pub mail_watchers: Mutex<HashMap<String, Arc<crate::mail_watch::WatchControl>>>,
    pub mail_delivery: Mutex<HashMap<String, String>>,
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn settings_round_trip_without_any_password_fields() {
        let path = std::env::temp_dir().join(format!("agent-island-config-test-{}-{}.json", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        struct Cleanup(PathBuf); impl Drop for Cleanup { fn drop(&mut self) { let _ = fs::remove_file(&self.0); } }
        let _cleanup = Cleanup(path.clone());
        let state = AppState::new(path.clone()); let mut config = AppConfig::default(); config.settings.theme = "light".into(); config.dock.edge = "right".into(); config.dock.anchor = Some(Point { x: -100.0, y: 300.0 });
        state.save(&config).unwrap(); let loaded = AppState::new(path.clone()); let config = loaded.config.lock().unwrap();
        assert_eq!(config.settings.theme, "light"); assert_eq!(config.dock.edge, "right"); assert!(!fs::read_to_string(path).unwrap().contains("password"));
    }
    #[test] fn legacy_settings_gain_display_defaults_and_new_values_round_trip() {
        let mut settings: Settings = serde_json::from_str(r#"{"theme":"light","opacity":81}"#).unwrap();
        assert_eq!(settings.display.scale, 100); assert_eq!(settings.display.mail_window, "standard"); assert_eq!(settings.theme, "light"); settings.validate().unwrap();
        settings.display.scale = 130; settings.display.mail_window = "large".into();
        let saved: Settings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(saved.display.scale, 130); assert_eq!(saved.display.mail_window, "large"); saved.validate().unwrap();
        settings.display.scale = 500; assert!(settings.validate().is_err());
        settings.display.scale = 100; settings.display.mail_window = "unknown".into(); assert!(settings.validate().is_err());
    }
    #[test] fn dock_fonts_migrate_validate_and_persist_independently() {
        let mut settings: Settings = serde_json::from_str(r#"{"display":{"scale":130,"titleSize":20,"mailWindow":"large"}}"#).unwrap();
        assert_eq!(settings.display.dock.scale, 100); assert_eq!(settings.display.dock.title_size, 14);
        settings.display.dock.scale = 115; settings.display.dock.meta_size = 11; settings.display.dock.value_size = 22; settings.validate().unwrap();
        let saved: Settings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(saved.display.scale, 130); assert_eq!(saved.display.title_size, 20); assert_eq!(saved.display.dock.scale, 115); assert_eq!(saved.display.dock.meta_size, 11);
        settings.display.dock.body_size = 100; assert!(settings.validate().is_err());
    }

    #[test]
    fn usage_fonts_default_validate_and_round_trip_independently() {
        let mut config: AppConfig = serde_json::from_str(
            r#"{"settings":{"theme":"light","display":{"scale":120,"titleSize":20,"dock":{"titleSize":18}}}}"#,
        ).unwrap();
        assert_eq!(config.settings.display.usage, UsageFontSettings::default());
        for usage in [
            UsageFontSettings { scale: 80, title_size: 12, body_size: 10, meta_size: 9 },
            UsageFontSettings { scale: 160, title_size: 26, body_size: 22, meta_size: 18 },
        ] {
            config.settings.display.usage = usage;
            config.settings.validate().unwrap();
            let encoded = serde_json::to_string(&config).unwrap();
            let restored: AppConfig = serde_json::from_str(&encoded).unwrap();
            assert_eq!(restored.settings.display.usage, usage);
            assert_eq!(restored.settings.display.scale, 120);
            assert_eq!(restored.settings.display.title_size, 20);
            assert_eq!(restored.settings.display.dock.title_size, 18);
        }
        for invalid in [
            UsageFontSettings { scale: 79, ..UsageFontSettings::default() },
            UsageFontSettings { scale: 161, ..UsageFontSettings::default() },
            UsageFontSettings { title_size: 11, ..UsageFontSettings::default() },
            UsageFontSettings { title_size: 27, ..UsageFontSettings::default() },
            UsageFontSettings { body_size: 9, ..UsageFontSettings::default() },
            UsageFontSettings { body_size: 23, ..UsageFontSettings::default() },
            UsageFontSettings { meta_size: 8, ..UsageFontSettings::default() },
            UsageFontSettings { meta_size: 19, ..UsageFontSettings::default() },
        ] {
            config.settings.display.usage = invalid;
            assert!(config.settings.validate().is_err());
        }
    }
}
impl AppState {
    pub fn new(path: PathBuf) -> Self {
        let config = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<AppConfig>(&bytes).ok()).unwrap_or_default();
        Self { config: Mutex::new(config), path, memos: Default::default(), peripherals: Default::default(), quota_lock: tokio::sync::Mutex::new(()), mail_lock: tokio::sync::Mutex::new(()), messages: Mutex::new(vec![]), deepseek_auth_failed: Mutex::new(None), recent_quota: Mutex::new(None), mail_auth_failed: Mutex::new(HashSet::new()), fullscreen_hidden: AtomicBool::new(false), codex: Default::default(), backup: Default::default(), update_install: Default::default(), mail_watchers: Mutex::new(HashMap::new()), mail_delivery: Mutex::new(HashMap::new()) }
    }
    pub fn save(&self, config: &AppConfig) -> Result<(), String> {
        if let Some(parent) = self.path.parent() { fs::create_dir_all(parent).map_err(|_| "无法创建配置目录")?; }
        let temporary = self.path.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(config).map_err(|_| "无法编码设置")?).map_err(|_| "无法写入设置")?;
        fs::rename(temporary, &self.path).map_err(|_| "无法保存设置".into())
    }
}
