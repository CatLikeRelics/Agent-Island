use crate::{balance_history::{credential_scope, BalanceChange, BalanceHistory, DailyBalanceChange}, codex, config::AppState, model::{AppConfig, Snapshot}, quota, secrets};
use chrono::{DateTime, Local, NaiveDate};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const COALESCE_FOR: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct Refresh {
    pub codex: Snapshot,
    pub deepseek: Snapshot,
    pub changes: Vec<BalanceChange>,
    pub daily: Vec<DailyBalanceChange>,
    pub observed_at: Option<String>,
}

pub struct RecentRefresh {
    completed: Instant,
    date: NaiveDate,
    codex_config: (String, String),
    deepseek_scope: Result<Option<String>, String>,
    result: Refresh,
}

impl RecentRefresh {
    fn matches(&self, config: &(String, String), scope: &Result<Option<String>, String>) -> bool {
        self.completed.elapsed() < COALESCE_FOR && self.date == Local::now().date_naive()
            && &self.codex_config == config && &self.deepseek_scope == scope
    }
}

fn configured_codex(config: &AppConfig) -> (String, String) {
    (config.codex_executable.clone(), config.codex_home.clone())
}

fn unavailable(provider: &str, previous: Option<&Snapshot>, error: String) -> Snapshot {
    let mut snapshot = previous.cloned().unwrap_or_else(|| Snapshot::empty(provider));
    snapshot.status = if previous.is_some() { "stale" } else { "error" }.into();
    snapshot.error = Some(error);
    snapshot
}

struct DeepSeekRefresh {
    snapshot: Snapshot,
    updated: Option<BalanceHistory>,
    changes: Vec<BalanceChange>,
    daily: Vec<DailyBalanceChange>,
    observed_at: Option<String>,
}

fn deepseek_result(history: Option<&BalanceHistory>, scope: Option<&str>, result: Result<Snapshot, String>) -> DeepSeekRefresh {
    let prior = history.filter(|history| scope == Some(history.scope.as_str()));
    let (snapshot, updated) = match (result, scope) {
        (Ok(snapshot), Some(scope)) => {
            let history = BalanceHistory::record(prior, scope, snapshot.clone());
            (snapshot, Some(history))
        }
        (Ok(_), None) => (unavailable("deepseek", None, "请在设置中配置 DeepSeek API Key".into()), None),
        (Err(error), _) => (unavailable("deepseek", prior.map(|history| &history.latest), error), None),
    };
    let available = updated.as_ref().or(prior);
    let changes = available.map(|history| history.changes.clone()).unwrap_or_default();
    let today = Local::now().date_naive();
    let daily = available.map(|history| history.daily(today)).unwrap_or_default();
    let observed_at = available.map(|history| history.latest.observed_at.clone());
    DeepSeekRefresh { snapshot, updated, changes, daily, observed_at }
}

fn replace_cache(config: &mut AppConfig, snapshot: Snapshot) {
    config.quota_cache.retain(|cached| cached.provider_id != snapshot.provider_id);
    config.quota_cache.push(snapshot);
}

pub fn query_codex(app: &AppHandle, config: &AppConfig, force: bool) -> (codex::Report, Result<Snapshot, String>) {
    let (report, result) = app.state::<AppState>().codex.query(config, force);
    let _ = app.emit_to("main", "codex-detected", &report);
    (report, result.or_else(|error| quota::local_codex(config).ok_or(error)))
}

pub fn update_codex_cache(config: &mut AppConfig, result: Result<Snapshot, String>) -> (Snapshot, bool) {
    let previous = config.quota_cache.iter().find(|cached| cached.provider_id == "codex");
    match result {
        Ok(snapshot) if snapshot.status == "ready" || previous.is_none_or(|cached| {
            DateTime::parse_from_rfc3339(&snapshot.observed_at).ok() > DateTime::parse_from_rfc3339(&cached.observed_at).ok()
        }) => {
            replace_cache(config, snapshot.clone());
            (snapshot, true)
        }
        Ok(snapshot) => (unavailable("codex", previous, snapshot.error.unwrap_or_else(|| "正在显示最近的 Codex 周期额度".into())), false),
        Err(error) => (unavailable("codex", previous, error), false),
    }
}

pub async fn refresh(app: &AppHandle, state: &AppState) -> Result<Refresh, String> {
    let _guard = state.quota_lock.lock().await;
    let config = state.config.lock().map_err(|_| "配置不可用")?.clone();
    let codex_config = configured_codex(&config);
    let key = secrets::get("deepseek");
    let scope = key.as_ref().map(|key| key.as_deref().map(credential_scope)).map_err(Clone::clone);
    if let Some(recent) = state.recent_quota.lock().map_err(|_| "额度状态不可用")?.as_ref().filter(|recent| recent.matches(&codex_config, &scope)) {
        return Ok(recent.result.clone());
    }

    let blocked_scope = state.deepseek_auth_failed.lock().map_err(|_| "额度状态不可用")?.clone();
    let blocked = blocked_scope.is_some() && scope.as_ref().ok().and_then(Option::as_ref) == blocked_scope.as_ref();
    let app = app.clone();
    let codex = tauri::async_runtime::spawn_blocking(move || query_codex(&app, &config, false).1);
    let deepseek = tauri::async_runtime::spawn_blocking(move || match key {
        Ok(Some(_)) if blocked => Err(quota::DEEPSEEK_AUTH_ERROR.into()),
        Ok(Some(key)) => quota::fetch_deepseek(&key),
        Ok(None) => Err("请在设置中配置 DeepSeek API Key".into()),
        Err(error) => Err(error),
    });
    let codex = codex.await.unwrap_or_else(|_| Err("Codex 查询任务失败".into()));
    let deepseek = deepseek.await.unwrap_or_else(|_| Err("DeepSeek 余额查询任务失败".into()));
    let current_scope = scope.as_ref().ok().and_then(|scope| scope.as_deref());
    if matches!(&deepseek, Err(error) if error == quota::DEEPSEEK_AUTH_ERROR) {
        *state.deepseek_auth_failed.lock().map_err(|_| "额度状态不可用")? = current_scope.map(str::to_owned);
    }

    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let mut next = config.clone();
    let (codex, changed) = update_codex_cache(&mut next, codex);
    let DeepSeekRefresh { snapshot: deepseek, updated, changes, daily, observed_at } =
        deepseek_result(config.deepseek_history.as_ref(), current_scope, deepseek);
    let save = changed || updated.is_some();
    if let Some(history) = updated {
        replace_cache(&mut next, history.latest.clone());
        next.deepseek_history = Some(history);
    }
    let mut result = Refresh { codex, deepseek, changes, daily, observed_at };
    if save {
        if let Err(error) = state.save(&next) {
            for snapshot in [&mut result.codex, &mut result.deepseek] {
                if snapshot.status == "ready" && snapshot.error.is_none() { snapshot.error = Some(error.clone()); }
            }
        }
        *config = next;
    }
    *state.recent_quota.lock().map_err(|_| "额度状态不可用")? = Some(RecentRefresh {
        completed: Instant::now(), date: Local::now().date_naive(), codex_config, deepseek_scope: scope, result: result.clone(),
    });
    Ok(result)
}

pub fn clear_deepseek_cache(config: &mut AppConfig) {
    config.deepseek_history = None;
    config.quota_cache.retain(|snapshot| snapshot.provider_id != "deepseek");
}

// Reset transient state only after the credential update succeeds.
pub fn reset_deepseek_refresh(state: &AppState) {
    *state.deepseek_auth_failed.lock().unwrap_or_else(|error| error.into_inner()) = None;
    *state.recent_quota.lock().unwrap_or_else(|error| error.into_inner()) = None;
}

// The caller holds quota_lock and the config lock across the credential write.
pub fn credential_updated(state: &AppState, config: &mut AppConfig, key_changed: bool) -> Result<(), String> {
    reset_deepseek_refresh(state);
    if key_changed {
        clear_deepseek_cache(config);
        state.save(config)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn offline_returns_last_verified_observation_and_change_for_the_same_key_only() {
        let now = chrono::Utc::now();
        let sample = |amount: &str, seconds_ago| {
            let mut snapshot = quota::normalize_deepseek(&json!({"balance_infos":[{"currency":"CNY","total_balance":amount}]})).unwrap();
            snapshot.observed_at = (now - chrono::TimeDelta::seconds(seconds_ago)).to_rfc3339();
            snapshot
        };
        let a = BalanceHistory::record(None, "scope", sample("10", 3));
        let b = BalanceHistory::record(Some(&a), "scope", sample("8", 2));
        let c = BalanceHistory::record(Some(&b), "scope", sample("8", 1));
        let DeepSeekRefresh { snapshot: cached, updated, changes, daily, observed_at } =
            deepseek_result(Some(&c), Some("scope"), Err("offline".into()));
        assert_eq!(cached.status, "stale");
        assert_eq!(cached.error.as_deref(), Some("offline"));
        assert_eq!(cached.balances[0].balance.as_deref(), Some("8"));
        assert!(updated.is_none());
        assert_eq!(changes[0].decrease, "2");
        assert_eq!(changes[0].to, b.latest.observed_at);
        assert_eq!(daily, c.daily(Local::now().date_naive()));
        assert_eq!(daily[0].decrease, "2");
        assert_eq!(observed_at.as_deref(), Some(c.latest.observed_at.as_str()));
        for scope in [Some("new"), None] {
            let DeepSeekRefresh { snapshot: empty, updated, changes, daily, observed_at } =
                deepseek_result(Some(&c), scope, Err("offline".into()));
            assert_eq!(empty.status, "error");
            assert!(empty.balances.iter().all(|balance| balance.balance.is_none()));
            assert!(updated.is_none() && changes.is_empty() && daily.is_empty() && observed_at.is_none());
        }
    }
}
