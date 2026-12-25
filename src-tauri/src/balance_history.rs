use crate::model::{first_usage_date, Balance, Snapshot, USAGE_HISTORY_DAYS};
use chrono::{DateTime, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SCALE: u32 = 18;
const UNIT: i128 = 10_i128.pow(SCALE);
const MAX_DAILY_ROWS: usize = USAGE_HISTORY_DAYS * 16;

// The API returns strings. Keep up to 18 integer and 18 fractional places in
// fixed-point units, with ample room for signed subtraction.
pub fn decimal_units(amount: &str) -> Option<i128> {
    parse_decimal(amount, 18)
}

fn parse_decimal(amount: &str, max_integer_places: usize) -> Option<i128> {
    let unsigned = amount.strip_prefix('-').unwrap_or(amount);
    let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if integer.is_empty() || (unsigned.contains('.') && fraction.is_empty())
        || !integer.bytes().chain(fraction.bytes()).all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let integer = integer.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    if integer.len() > max_integer_places || fraction.len() > SCALE as usize {
        return None;
    }
    let whole = if integer.is_empty() { 0 } else { integer.parse::<i128>().ok()? };
    let fractional = if fraction.is_empty() { 0 } else { fraction.parse::<i128>().ok()? };
    let units = whole.checked_mul(UNIT)?.checked_add(fractional * 10_i128.pow(SCALE - fraction.len() as u32))?;
    Some(if amount.starts_with('-') { -units } else { units })
}

fn positive_decimal(units: i128) -> String {
    let whole = units / UNIT;
    if units % UNIT == 0 {
        return whole.to_string();
    }
    let fraction = format!("{:018}", units % UNIT);
    format!("{whole}.{}", fraction.trim_end_matches('0'))
}

pub fn credential_scope(key: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"Agent Island DeepSeek balance history\0");
    hash.update(key.as_bytes());
    format!("{:x}", hash.finalize())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceChange {
    pub currency: String,
    pub decrease: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct DailyBalanceChange {
    pub date: NaiveDate,
    pub currency: String,
    pub decrease: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceHistory {
    pub scope: String,
    pub latest: Snapshot,
    previous: Option<Snapshot>,
    #[serde(default)]
    pub changes: Vec<BalanceChange>,
    #[serde(default)]
    daily: Vec<DailyBalanceChange>,
    // Keep the last valid time through a rollback even though the legacy
    // latest sample starts a fresh pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    daily_observed_through: Option<DateTime<Utc>>,
}

impl BalanceHistory {
    pub fn record(prior: Option<&Self>, scope: &str, latest: Snapshot) -> Self {
        Self::record_at(prior, scope, latest, Local::now().date_naive())
    }

    fn record_at(prior: Option<&Self>, scope: &str, latest: Snapshot, today: NaiveDate) -> Self {
        let to = instant(&latest);
        let mut next = Self {
            scope: scope.into(),
            latest,
            previous: None,
            changes: vec![],
            daily: vec![],
            daily_observed_through: to,
        };
        let Some(prior) = prior.filter(|history| history.scope == scope) else {
            return next;
        };
        let from = instant(&prior.latest);
        let through = prior.daily_observed_through.max(from);
        next.daily_observed_through = through.max(to);
        let first = first_usage_date(today);
        next.daily = prior.daily.iter().filter(|entry| entry.date >= first).cloned().collect();

        if let (Some(from), Some(to)) = (from, to) {
            if from < to {
                next.previous = Some(prior.latest.clone());
                let from_date = from.with_timezone(&Local).date_naive();
                let date = to.with_timezone(&Local).date_naive();
                let record_daily = Some(from) == through && (first..=today).contains(&date);
                for balance in &next.latest.balances {
                    let Some(before) = prior.latest.balances.iter().find(|old| old.currency == balance.currency) else { continue };
                    let Some(delta) = amount(before).zip(amount(balance)).map(|(before, after)| before - after) else { continue };
                    if delta < 0 || component_increased(before, balance) {
                        continue;
                    }
                    if delta > 0 {
                        next.changes.push(BalanceChange {
                            currency: balance.currency.clone(), decrease: positive_decimal(delta),
                            from: prior.latest.observed_at.clone(), to: next.latest.observed_at.clone(),
                        });
                    } else if let Some(change) = prior.changes.iter().find(|change| change.currency == balance.currency) {
                        next.changes.push(change.clone());
                    }
                    if record_daily && (delta > 0 || from_date == date) && comparable_components(before, balance) {
                        add_daily_change(&mut next.daily, date, &balance.currency, delta);
                    }
                }
            }
        }
        next.daily.sort_unstable_by(|a, b| (a.date, &a.currency).cmp(&(b.date, &b.currency)));
        if next.daily.len() > MAX_DAILY_ROWS {
            next.daily.drain(..next.daily.len() - MAX_DAILY_ROWS);
        }
        next
    }

    pub fn daily(&self, today: NaiveDate) -> Vec<DailyBalanceChange> {
        let dates = first_usage_date(today)..=today;
        self.daily.iter().filter(|entry| dates.contains(&entry.date)).take(MAX_DAILY_ROWS).cloned().collect()
    }
}

fn instant(snapshot: &Snapshot) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(&snapshot.observed_at).ok().map(|time| time.to_utc())
}

fn add_daily_change(rows: &mut Vec<DailyBalanceChange>, date: NaiveDate, currency: &str, delta: i128) {
    if let Some(row) = rows.iter_mut().find(|row| row.date == date && row.currency == currency) {
        if delta > 0 {
            if let Some(sum) = parse_decimal(&row.decrease, 21).and_then(|amount| amount.checked_add(delta)).filter(|sum| *sum >= 0) {
                row.decrease = positive_decimal(sum);
            }
        }
    } else {
        rows.push(DailyBalanceChange { date, currency: currency.into(), decrease: positive_decimal(delta) });
    }
}

fn amount(balance: &Balance) -> Option<i128> {
    decimal_units(balance.balance.as_deref()?)
}

fn comparable_components(before: &Balance, after: &Balance) -> bool {
    [
        (&before.topped_up_balance, &after.topped_up_balance),
        (&before.granted_balance, &after.granted_balance),
    ].into_iter().all(|(before, after)| match (before, after) {
        (None, None) => true,
        (Some(before), Some(after)) => decimal_units(before).is_some() && decimal_units(after).is_some(),
        _ => false,
    })
}

fn component_increased(before: &Balance, after: &Balance) -> bool {
    [
        (&before.topped_up_balance, &after.topped_up_balance),
        (&before.granted_balance, &after.granted_balance),
    ].into_iter().any(|(before, after)| {
        matches!((before.as_deref().and_then(decimal_units), after.as_deref().and_then(decimal_units)),
            (Some(before), Some(after)) if after > before)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::AppConfig, quota::normalize_deepseek};
    use chrono::{Days, TimeZone};
    use serde_json::json;

    fn sample(second: u32, cny: &str, usd: &str, top_up: Option<&str>) -> Snapshot {
        let mut result = normalize_deepseek(&json!({ "balance_infos": [
            { "currency": "CNY", "total_balance": cny, "topped_up_balance": top_up },
            { "currency": "USD", "total_balance": usd },
        ] })).unwrap();
        result.observed_at = format!("2026-11-29T00:00:{second:02}Z");
        result
    }

    fn local_sample(date: NaiveDate, second: u32, cny: &str, usd: &str, top_up: Option<&str>) -> Snapshot {
        let mut snapshot = sample(second, cny, usd, top_up);
        let time = date.and_hms_opt(12, 0, second).unwrap();
        snapshot.observed_at = Local.from_local_datetime(&time).earliest().unwrap().to_utc().to_rfc3339();
        snapshot
    }

    fn daily(date: NaiveDate, currency: &str, decrease: &str) -> DailyBalanceChange {
        DailyBalanceChange { date, currency: currency.into(), decrease: decrease.into() }
    }

    #[test]
    fn daily_accumulates_distinct_pairs_and_assigns_cross_day_decreases_to_the_later_date() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let yesterday = today.checked_sub_days(Days::new(1)).unwrap();
        let record = |prior, date, second, cny, usd| {
            BalanceHistory::record_at(prior, "key", local_sample(date, second, cny, usd, None), today)
        };
        let a = record(None, yesterday, 1, "2", "9");
        assert!(a.daily(today).is_empty());
        let b = record(Some(&a), yesterday, 2, "1.8", "9");
        let c = record(Some(&b), today, 3, "1.8", "8");
        assert_eq!(c.daily(today), [daily(yesterday, "CNY", "0.2"), daily(yesterday, "USD", "0"), daily(today, "USD", "1")]);
        let d = record(Some(&c), today, 4, "1.7", "8");
        let e = record(Some(&d), today, 5, "1.7", "7.5");
        let final_sample = record(Some(&e), today, 6, "1.5", "7.5");
        assert_eq!(final_sample.daily(today), [
            daily(yesterday, "CNY", "0.2"), daily(yesterday, "USD", "0"),
            daily(today, "CNY", "0.3"), daily(today, "USD", "1.5"),
        ]);
        assert_eq!(final_sample.changes[1].decrease, "0.5");
        let stored: BalanceHistory = serde_json::from_str(&serde_json::to_string(&final_sample).unwrap()).unwrap();
        assert_eq!(stored.daily(today), final_sample.daily(today));
    }

    #[test]
    fn daily_skips_recharges_ambiguous_components_and_clock_rollback() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let record = |prior, key, second, cny, usd, component| {
            BalanceHistory::record_at(prior, key, local_sample(today, second, cny, usd, component), today)
        };
        let a = record(None, "key", 1, "4", "10", Some("1"));
        let b = record(Some(&a), "key", 2, "3", "11", Some("2"));
        assert!(b.daily(today).is_empty());
        let c = record(Some(&b), "key", 5, "2", "11", None);
        assert_eq!(c.daily(today), [daily(today, "USD", "0")]);
        let rollback = record(Some(&c), "key", 3, "1.9", "9", None);
        let during = record(Some(&rollback), "key", 4, "1.8", "8", None);
        let recovery = record(Some(&during), "key", 6, "1.7", "7", None);
        assert_eq!(recovery.daily(today), c.daily(today));
        let next = record(Some(&recovery), "key", 7, "1.6", "6", None);
        assert_eq!(next.daily(today), [daily(today, "CNY", "0.1"), daily(today, "USD", "1")]);
        let changed_key = record(Some(&next), "different", 8, "1", "1", None);
        assert!(changed_key.daily(today).is_empty());
    }

    #[test]
    fn history_is_pruned_and_legacy_changes_are_not_replayed() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let first = first_usage_date(today);
        let old = first.checked_sub_days(Days::new(1)).unwrap();
        let a = BalanceHistory::record_at(None, "key", local_sample(old, 1, "2", "2", None), old);
        let b = BalanceHistory::record_at(Some(&a), "key", local_sample(old, 2, "1", "2", None), old);
        assert_eq!(b.daily(old).len(), 2);
        let c = BalanceHistory::record_at(Some(&b), "key", local_sample(first, 1, "0.9", "2", None), today);
        assert_eq!(c.daily, [daily(first, "CNY", "0.1")]);

        let mut old_config = serde_json::to_value(&c).unwrap();
        old_config.as_object_mut().unwrap().retain(|key, _| key != "daily" && key != "dailyObservedThrough");
        let old_history: BalanceHistory = serde_json::from_value(old_config).unwrap();
        assert_eq!(old_history.changes[0].decrease, "0.1");
        assert!(old_history.daily(today).is_empty());
        let refreshed = BalanceHistory::record_at(Some(&old_history), "key", local_sample(first, 2, "0.9", "2", None), today);
        assert_eq!(refreshed.daily(today), [daily(first, "CNY", "0"), daily(first, "USD", "0")]);
        assert_eq!(refreshed.changes[0].decrease, "0.1");
    }

    #[test]
    fn repeated_balances_retain_each_currencies_original_decrease() {
        let a = BalanceHistory::record(None, "first", sample(1, "0.30", "10", None));
        assert!(a.changes.is_empty());
        let b = BalanceHistory::record(Some(&a), "first", sample(2, "0.20", "8", None));
        let c = BalanceHistory::record(Some(&b), "first", sample(3, "0.2", "7", None));
        assert_eq!(c.changes[0].decrease, "0.1");
        assert_eq!(c.changes[0].from, a.latest.observed_at);
        assert_eq!(c.changes[0].to, b.latest.observed_at);
        assert_eq!(c.changes[1].decrease, "1");
        assert_eq!(c.changes[1].to, c.latest.observed_at);
        assert_eq!(c.previous.unwrap().observed_at, b.latest.observed_at);
    }

    #[test]
    fn recharge_and_key_changes_clear_decreases() {
        let a = BalanceHistory::record(None, "first", sample(1, "2", "10", Some("1")));
        let b = BalanceHistory::record(Some(&a), "first", sample(2, "1.5", "8", Some("1")));
        let c = BalanceHistory::record(Some(&b), "first", sample(3, "1.4", "9", Some("1.1")));
        assert!(c.changes.is_empty());
        let d = BalanceHistory::record(Some(&b), "different", sample(3, "1", "7", None));
        assert!(d.changes.is_empty());
        assert!(d.previous.is_none());
    }

    #[test]
    fn old_config_has_no_credential_bound_baseline() {
        let mut config: AppConfig = serde_json::from_value(json!({"codexHome":"old-home"})).unwrap();
        assert!(config.deepseek_history.is_none());
        assert_eq!(config.codex_home, "old-home");
        let scope = credential_scope("test-only-key");
        config.deepseek_history = Some(BalanceHistory::record(None, &scope, sample(1, "10", "5", None)));
        let encoded = serde_json::to_string(&config).unwrap();
        assert!(!encoded.contains("test-only-key"));
        let decoded: AppConfig = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.deepseek_history.unwrap().scope, scope);
    }
}
