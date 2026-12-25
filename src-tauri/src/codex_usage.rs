use crate::{model::{first_usage_date, AppConfig}, quota::codex_home};
use chrono::{DateTime, Local, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, HashMap}, fs::File, io::{self, BufRead, BufReader, Read}, path::Path};

const MAX_EXACT_INTEGER: u64 = (1 << 53) - 1;
const MAX_LINE_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    input_tokens: u64,
    output_tokens: u64,
    total_tokens: u64,
}

impl Tokens {
    fn parse(value: &Value) -> Option<Self> {
        let field = |key| match value.get(key) {
            None | Some(Value::Null) => Some(None),
            Some(field) => field.as_u64().filter(|n| *n <= MAX_EXACT_INTEGER).map(Some),
        };
        let (input, output, total) = (field("input_tokens")?, field("output_tokens")?, field("total_tokens")?);
        match (input, output, total) {
            (Some(input), Some(output), Some(total)) => Some(Self::new(input, output, total)),
            (Some(input), Some(output), None) if input + output <= MAX_EXACT_INTEGER => Some(Self::new(input, output, input + output)),
            (Some(input), None, Some(total)) => Some(Self::new(input, total.checked_sub(input)?, total)),
            (None, Some(output), Some(total)) => Some(Self::new(total.checked_sub(output)?, output, total)),
            _ => None,
        }
    }

    fn new(input_tokens: u64, output_tokens: u64, total_tokens: u64) -> Self {
        Self { input_tokens, output_tokens, total_tokens }
    }

    fn difference(self, baseline: Self) -> Option<Self> {
        Some(Self::new(self.input_tokens.checked_sub(baseline.input_tokens)?,
            self.output_tokens.checked_sub(baseline.output_tokens)?, self.total_tokens.checked_sub(baseline.total_tokens)?))
    }

    fn add(self, other: Self) -> Option<Self> {
        let sum = Self::new(self.input_tokens + other.input_tokens, self.output_tokens + other.output_tokens,
            self.total_tokens + other.total_tokens);
        [sum.input_tokens, sum.output_tokens, sum.total_tokens].into_iter()
            .all(|n| n <= MAX_EXACT_INTEGER).then_some(sum)
    }
}

#[derive(Debug, Default)]
pub struct LocalUsage {
    pub tokens: Option<Tokens>,
    pub daily: Vec<DailyTokens>,
    pub error: Option<String>,
    pub coverage_note: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DailyTokens {
    date: NaiveDate,
    #[serde(flatten)]
    tokens: Tokens,
}

#[derive(Debug)]
struct Point {
    total: Tokens,
    last_increment: Option<Tokens>,
    time: Option<DateTime<Utc>>,
    gap_before: bool,
}

#[derive(Debug, Default)]
struct Trace {
    parent: Option<String>,
    started_at: Option<DateTime<Utc>>,
    continuation: bool,
    zero_baseline: bool,
    points: Vec<Point>,
    partial: bool,
}

impl Trace {
    fn score(&self) -> (Option<u64>, usize, usize, bool) {
        (
            self.points.last().map(|point| point.total.total_tokens),
            self.points.len(),
            self.points.iter().filter(|point| point.time.is_some()).count(),
            !self.partial,
        )
    }
}

struct SessionTraces {
    // Active and archived copies still share one endpoint for the summary.
    best: Trace,
    original: Option<Trace>,
}

impl SessionTraces {
    fn consider(&mut self, candidate: Trace) {
        let other = if candidate.score() > self.best.score() {
            std::mem::replace(&mut self.best, candidate)
        } else {
            candidate
        };
        if !self.best.continuation {
            self.original = None;
        } else if !other.continuation && !other.points.is_empty()
            && self.original.as_ref().is_none_or(|original| other.score() > original.score())
        {
            self.original = Some(other);
        }
    }

    fn verified_prefix(&self) -> Option<(&Trace, Tokens)> {
        let original = self.original.as_ref()?;
        if self.best.parent.is_some() || original.parent.is_some() {
            return None;
        }
        let end = original.points.last()?;
        let first = self.best.points.first()?;
        let checkpoint = end.total;
        let counters_connect = first.total == checkpoint
            || first.last_increment.and_then(|last| first.total.difference(last)) == Some(checkpoint);
        let end_time = end.time?;
        // A restored segment can repeat the last snapshot or begin with a new
        // call. In either case the original must end before that segment.
        (counters_connect && end_time < first.time?
            && self.best.started_at.is_none_or(|start| end_time <= start))
            .then_some((original, checkpoint))
    }
}

#[derive(Eq, Hash, PartialEq)]
enum Identity {
    Session(String),
    File([u8; 32]),
}

fn event_time(value: &Value) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value.as_str()?).ok().map(|time| time.to_utc())
}

fn trace(reader: impl BufRead) -> io::Result<(Identity, Trace)> {
    let mut reader = reader;
    let mut result = Trace::default();
    let mut id = None;
    let mut digest = Sha256::new();
    let mut line = Vec::new();
    let mut gap = false;
    loop {
        line.clear();
        if reader.by_ref().take(MAX_LINE_BYTES + 1).read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if id.is_none() {
            digest.update(&line);
        }
        let relevant = [b"\"session_meta\"".as_slice(), b"\"token_count\"".as_slice()].iter()
            .any(|marker| line.windows(marker.len()).any(|bytes| bytes == *marker));
        if line.len() as u64 > MAX_LINE_BYTES {
            gap |= relevant;
            result.partial |= relevant;
            if !line.ends_with(b"\n") {
                reader.skip_until(b'\n')?;
            }
            continue;
        }
        if !relevant {
            // Most rollout lines are unrelated and can be large. Recognize
            // obvious truncation without parsing every message or tool result.
            let trimmed = line.trim_ascii();
            gap |= !trimmed.is_empty()
                && !(trimmed.starts_with(b"{") && trimmed.ends_with(b"}"))
                && serde_json::from_slice::<Value>(trimmed).is_err();
            continue;
        }
        let Ok(event) = serde_json::from_slice::<Value>(&line) else {
            gap = true;
            result.partial = true;
            continue;
        };
        let payload = &event["payload"];
        if event["type"] == "session_meta" {
            if let Some(meta_id) = payload["id"].as_str().filter(|id| !id.is_empty()) {
                match &id {
                    None => {
                        id = Some(meta_id.to_owned());
                        result.parent = payload["forked_from_id"].as_str().filter(|parent| !parent.is_empty()).map(str::to_owned);
                        result.continuation = payload["history_base"]["thread_id"].as_str() == Some(meta_id);
                        let envelope_time = event_time(&event["timestamp"]);
                        result.started_at = if result.continuation {
                            envelope_time
                        } else {
                            event_time(&payload["timestamp"]).or(envelope_time)
                        };
                    }
                    Some(child) if result.parent.is_none() && child != meta_id => result.parent = Some(meta_id.into()),
                    _ => (),
                }
            }
        }
        if event["type"] != "event_msg" || payload["type"] != "token_count" {
            continue;
        }
        let info = payload.get("info").unwrap_or(payload);
        let raw_total = &info["total_token_usage"];
        let Some(total) = Tokens::parse(raw_total) else {
            gap |= !raw_total.is_null();
            result.partial |= !raw_total.is_null();
            continue;
        };
        if total.total_tokens == 0 {
            if total == Tokens::default() {
                if result.points.is_empty() {
                    result.zero_baseline = true;
                    gap = false;
                } else {
                    gap = true;
                    result.partial = true;
                }
            } else {
                gap = true;
                result.partial = true;
            }
            continue;
        }
        match result.points.last() {
            Some(previous) if previous.total == total => continue,
            // A decreasing snapshot can be a replay or a reset with an unknown
            // baseline. Retain the high-water sequence rather than double count it.
            Some(previous) if total.difference(previous.total).is_none() => {
                result.partial = true;
                gap = true;
                continue;
            }
            _ => (),
        }
        result.points.push(Point {
            total,
            last_increment: Tokens::parse(&info["last_token_usage"]),
            time: event_time(&event["timestamp"]),
            gap_before: std::mem::take(&mut gap),
        });
    }
    Ok((id.map(Identity::Session).unwrap_or_else(|| Identity::File(digest.finalize().into())), result))
}

fn shared_baseline(child: &Trace, parent: &Trace) -> Option<Tokens> {
    let first = child.points.first()?;
    // A copied fork can rewrite every envelope timestamp. Match the cumulative
    // prefix against its declared parent, including a copied suffix after pruning.
    if let Some(start) = parent.points.iter().position(|point| point.total == first.total) {
        let mut parent = parent.points[start + 1..].iter().map(|point| point.total).peekable();
        let mut child = child.points[1..].iter().map(|point| point.total).peekable();
        let mut baseline = first.total;
        while let (Some(&a), Some(&b)) = (child.peek(), parent.peek()) {
            if a == b {
                baseline = a;
                child.next();
                parent.next();
            } else if b.difference(a).is_some() {
                child.next();
            } else if a.difference(b).is_some() {
                parent.next();
            } else {
                break;
            }
        }
        return Some(baseline);
    }
    // A reference-backed fork may record only its own calls. Accept the first
    // increment when subtracting it lands on a known parent checkpoint (or zero).
    let baseline = first.total.difference(first.last_increment?)?;
    (baseline == Tokens::default() || parent.points.iter().any(|point| point.total == baseline)).then_some(baseline)
}

fn daily_increments(trace: &Trace, baseline: Tokens, today: NaiveDate, mut add: impl FnMut(NaiveDate, Tokens)) -> bool {
    let mut previous = baseline;
    let mut time_through = trace.started_at.filter(|_| trace.parent.is_none());
    let mut partial = false;
    let dates = first_usage_date(today)..=today;
    for (index, point) in trace.points.iter().enumerate() {
        let Some(delta) = point.total.difference(previous) else { continue };
        if delta == Tokens::default() {
            continue;
        }
        previous = point.total;
        // Keep the cumulative baseline even if the change cannot be dated.
        let Some(time) = point.time.filter(|time| time_through.is_none_or(|through| *time >= through)) else {
            partial = true;
            continue;
        };
        time_through = Some(time);
        let date = time.with_timezone(&Local).date_naive();
        if date > today {
            partial = true;
        }
        if !dates.contains(&date) {
            continue;
        }
        let known_start = !trace.continuation && (trace.zero_baseline
            || trace.started_at.is_some_and(|start| start.with_timezone(&Local).date_naive() == date));
        let uncertain = point.gap_before
            || (index == 0 && trace.parent.is_none() && baseline == Tokens::default() && !known_start);
        let increment = if uncertain {
            // A first snapshot or a jump after a damaged record can include
            // earlier activity. Its explicit last call is still attributable.
            let last = point.last_increment.filter(|last| delta.difference(*last).is_some());
            partial |= last != Some(delta);
            last.unwrap_or_default()
        } else {
            delta
        };
        if increment != Tokens::default() {
            add(date, increment);
        }
    }
    partial
}

fn collect(home: &Path, today: NaiveDate) -> LocalUsage {
    let mut traces = HashMap::<Identity, SessionTraces>::new();
    let mut summary_incomplete = false;
    let mut daily_incomplete = false;
    for root in [home.join("sessions"), home.join("archived_sessions")] {
        match root.try_exists() {
            Ok(false) => continue,
            Err(_) => { summary_incomplete = true; continue; }
            Ok(true) => (),
        }
        for entry in walkdir::WalkDir::new(root).min_depth(1).sort_by_file_name() {
            let Ok(entry) = entry else { summary_incomplete = true; continue };
            if !entry.file_type().is_file() || entry.path().extension().is_none_or(|ext| ext != "jsonl") {
                continue;
            }
            let Ok((id, candidate)) = File::open(entry.path()).and_then(|file| trace(BufReader::new(file))) else {
                summary_incomplete = true;
                continue;
            };
            match traces.entry(id) {
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    entry.get_mut().consider(candidate);
                }
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(SessionTraces { best: candidate, original: None });
                }
            }
        }
    }

    let mut total = Some(Tokens::default());
    let mut days = BTreeMap::<_, Option<Tokens>>::new();
    for session in traces.values() {
        let trace = &session.best;
        summary_incomplete |= trace.partial;
        let Some(last) = trace.points.last() else { continue };
        let baseline = match &trace.parent {
            None => Tokens::default(),
            Some(parent_id) => {
                let source = traces.get(&Identity::Session(parent_id.clone()));
                let Some(baseline) = source.and_then(|parent| shared_baseline(trace, &parent.best)) else {
                    // A copied fork can contain more inherited growth after its
                    // first point. Omit this trace when its baseline is unknown.
                    summary_incomplete = true;
                    continue;
                };
                baseline
            }
        };
        if let Some(delta) = last.total.difference(baseline) {
            total = total.and_then(|sum| sum.add(delta));
            let mut add = |date, increment| {
                let day = days.entry(date).or_insert(Some(Tokens::default()));
                *day = day.and_then(|sum| sum.add(increment));
            };
            let daily_baseline = if let Some((original, checkpoint)) = session.verified_prefix() {
                daily_incomplete |= daily_increments(original, Tokens::default(), today, &mut add);
                checkpoint
            } else {
                baseline
            };
            daily_incomplete |= daily_increments(trace, daily_baseline, today, add);
        }
    }
    daily_incomplete |= days.values().any(Option::is_none);
    let tokens = total.filter(|total| *total != Tokens::default());
    let error = if total.is_none() {
        Some("Codex 本地 Token 汇总超出可精确显示的范围".into())
    } else if tokens.is_none() && summary_incomplete {
        Some("未能从 Codex 本地日志读出可确认的 Token 记录".into())
    } else {
        None
    };
    let coverage_note = match (summary_incomplete, daily_incomplete) {
        (true, _) if tokens.is_some() => Some("部分本地记录无法核实，统计仅包含可确认的 Token。".into()),
        (false, true) => Some("部分 Token 缺少可确认的调用日期，仅计入总计。图表显示可按日归属的记录。".into()),
        _ => None,
    };
    LocalUsage {
        tokens,
        daily: days.into_iter().filter_map(|(date, tokens)| Some(DailyTokens { date, tokens: tokens? })).collect(),
        error,
        coverage_note,
    }
}

pub fn read(config: &AppConfig) -> LocalUsage {
    let Some(home) = codex_home(&config.codex_home) else {
        return LocalUsage { error: Some("未找到 Codex 数据目录".into()), ..LocalUsage::default() };
    };
    collect(&home, Local::now().date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Days, TimeZone};
    use serde_json::json;
    use std::{fs, path::PathBuf};

    #[test]
    #[ignore = "reads the current user's real Codex logs and reports coverage only"]
    fn local_logs_distinguish_partial_coverage_from_a_read_failure() {
        let usage = read(&AppConfig::default());
        assert!(usage.tokens.is_some(), "no readable local Token totals");
        assert!(!usage.daily.is_empty(), "no readable daily Token records");
        assert!(usage.error.is_none(), "local Token totals failed to load");
        eprintln!("Usable totals and chart data; coverage: {:?}", usage.coverage_note);
    }

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("agent-island-usage-{}-{}", std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
            for folder in ["sessions", "archived_sessions"] { fs::create_dir_all(path.join(folder)).unwrap(); }
            Self(path)
        }

        fn write(&self, path: &str, lines: &[String]) {
            fs::write(self.0.join(path), lines.join("\n")).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            for folder in ["sessions", "archived_sessions"] {
                let dir = self.0.join(folder);
                for file in fs::read_dir(&dir).unwrap().flatten() { let _ = fs::remove_file(file.path()); }
                let _ = fs::remove_dir(dir);
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    fn meta(id: &str, parent: Option<&str>) -> String {
        json!({"type":"session_meta","payload":{"id":id,"forked_from_id":parent}}).to_string()
    }

    fn point(timestamp: &str, input: u64, output: u64, last: Option<Value>) -> String {
        json!({"timestamp":timestamp,"type":"event_msg","payload":{"type":"token_count","info":{
            "total_token_usage":{"input_tokens":input,"output_tokens":output,"total_tokens":input+output},
            "last_token_usage":last
        }}}).to_string()
    }

    fn timestamp(date: NaiveDate, hour: u32, minute: u32) -> String {
        Local.from_local_datetime(&date.and_hms_opt(hour, minute, 0).unwrap())
            .earliest().unwrap().to_utc().to_rfc3339()
    }

    fn daily(date: NaiveDate, input: u64, output: u64) -> DailyTokens {
        DailyTokens { date, tokens: Tokens::new(input, output, input + output) }
    }

    #[test]
    fn resumed_rollout_does_not_charge_inherited_tokens_to_the_new_session_meta_date() {
        let fixture = Fixture::new();
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let yesterday = today.checked_sub_days(Days::new(1)).unwrap();
        let mut continuation = [
            json!({"type":"session_meta","timestamp":timestamp(today, 10, 0),"payload":{
                "id":"resumed","timestamp":timestamp(today, 10, 0),
                "history_base":{"thread_id":"resumed","end_ordinal_exclusive":892,"end_byte_offset":174221}
            }}).to_string(),
            point(&timestamp(today, 10, 1), 19_000_000, 521_311, Some(json!({
                "input_tokens":350_000,"output_tokens":11_492,"total_tokens":361_492
            }))),
            point(&timestamp(today, 10, 2), 19_000_010, 521_313, None),
        ];
        fixture.write("sessions/resumed.jsonl", &continuation);
        fixture.write("archived_sessions/resumed-copy.jsonl", &continuation);

        let missing_prefix = collect(&fixture.0, today);
        assert_eq!(missing_prefix.tokens, Some(Tokens::new(19_000_010, 521_313, 19_521_323)));
        assert_eq!(missing_prefix.daily, [daily(today, 350_010, 11_494)]);
        assert!(missing_prefix.error.is_none());
        assert!(missing_prefix.coverage_note.as_deref().unwrap().contains("调用日期"));

        let mut resumed_meta: Value = serde_json::from_str(&continuation[0]).unwrap();
        resumed_meta["payload"]["timestamp"] = json!(timestamp(yesterday, 8, 0));
        continuation[0] = resumed_meta.to_string();
        fixture.write("sessions/resumed.jsonl", &continuation);
        fixture.write("archived_sessions/resumed-copy.jsonl", &continuation);
        let original_meta = json!({"type":"session_meta","timestamp":timestamp(yesterday, 8, 0),
            "payload":{"id":"resumed"}}).to_string();
        fixture.write("archived_sessions/original.jsonl", &[
            original_meta.clone(), point(&timestamp(yesterday, 9, 0), 18_650_000, 509_819, None),
        ]);
        let complete = collect(&fixture.0, today);
        assert_eq!(complete.tokens, missing_prefix.tokens);
        assert_eq!(complete.daily, [daily(yesterday, 18_650_000, 509_819), daily(today, 350_010, 11_494)]);
        assert!(complete.error.is_none());
        assert!(complete.coverage_note.is_none());

        fixture.write("archived_sessions/original.jsonl", &[
            original_meta.clone(), point(&timestamp(yesterday, 9, 0), 19_000_000, 521_311, None),
        ]);
        let replayed_boundary = collect(&fixture.0, today);
        assert_eq!(replayed_boundary.tokens, missing_prefix.tokens);
        assert_eq!(replayed_boundary.daily, [daily(yesterday, 19_000_000, 521_311), daily(today, 10, 2)]);
        assert!(replayed_boundary.error.is_none());

        fixture.write("archived_sessions/original.jsonl", &[
            original_meta, point(&timestamp(yesterday, 9, 0), 18_650_001, 509_819, None),
        ]);
        let ambiguous = collect(&fixture.0, today);
        assert_eq!(ambiguous.tokens, missing_prefix.tokens);
        assert_eq!(ambiguous.daily, missing_prefix.daily);
        assert!(ambiguous.error.is_none());
        assert!(ambiguous.coverage_note.is_some());
    }

    #[test]
    fn resume_with_fully_dated_usage_does_not_report_missing_history() {
        let fixture = Fixture::new();
        let today = Local::now().date_naive();
        fixture.write("sessions/resume.jsonl", &[
            json!({"type":"session_meta","timestamp":timestamp(today, 10, 0),"payload":{
                "id":"resumed","history_base":{"thread_id":"resumed","end_ordinal_exclusive":3}
            }}).to_string(),
            point(&timestamp(today, 10, 1), 10, 2, Some(json!({"input_tokens":10,"output_tokens":2}))),
            point(&timestamp(today, 10, 2), 15, 3, None),
            r#"{"type":"response_item","payload":"#.into(),
        ]);
        let result = collect(&fixture.0, today);
        assert_eq!(result.tokens, Some(Tokens::new(15, 3, 18)));
        assert_eq!(result.daily, [daily(today, 15, 3)]);
        assert!(result.error.is_none());
        assert!(result.coverage_note.is_none());
    }

    #[test]
    fn local_days_share_the_summary_dedup_and_fork_baseline() {
        let fixture = Fixture::new();
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let first = first_usage_date(today);
        let earlier = first.checked_sub_days(Days::new(1)).unwrap();
        let yesterday = today.checked_sub_days(Days::new(1)).unwrap();
        let old = point(&timestamp(earlier, 12, 0), 10, 2, Some(json!({"input_tokens":10,"output_tokens":2})));
        let edge = point(&timestamp(first, 12, 0), 12, 3, None);
        let a = point(&timestamp(yesterday, 23, 59), 15, 4, None);
        let b = point(&timestamp(today, 0, 1), 20, 6, None);
        let parent = [meta("parent", None), old, edge, a, b];
        fixture.write("sessions/parent.jsonl", &parent);
        fixture.write("archived_sessions/duplicate.jsonl", &parent);
        fixture.write("sessions/fork.jsonl", &[
            meta("child", Some("parent")),
            point(&timestamp(today, 11, 0), 15, 4, None),
            point(&timestamp(today, 11, 1), 20, 6, None),
            point(&timestamp(today, 11, 2), 24, 7, None),
            point(&timestamp(today, 11, 3), 24, 7, None),
        ]);
        fixture.write("sessions/reference.jsonl", &[
            meta("reference", Some("parent")),
            point(&timestamp(today, 12, 0), 22, 9, Some(json!({"input_tokens":2,"output_tokens":3}))),
        ]);
        let result = collect(&fixture.0, today);
        assert_eq!(result.tokens, Some(Tokens::new(26, 10, 36)));
        assert_eq!(result.daily, [daily(first, 2, 1), daily(yesterday, 3, 1), daily(today, 11, 6)]);
        assert!(result.error.is_none());
        assert_eq!(serde_json::to_value(&result.daily[2]).unwrap(),
            json!({"date":"2026-11-30","inputTokens":11,"outputTokens":6,"totalTokens":17}));
    }

    #[test]
    fn date_and_counter_discontinuities_preserve_only_attributable_daily_growth() {
        let fixture = Fixture::new();
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let time = |minute| timestamp(today, 12, minute);
        fixture.write("sessions/unreliable.jsonl", &[
            meta("file", None),
            point(&time(1), 10, 4, Some(json!({"input_tokens":3,"output_tokens":1}))),
            point("", 14, 6, None),
            point(&time(3), 16, 7, None),
            point(&time(2), 18, 8, None),
            r#"{"type":"event_msg","payload":{"type":"token_count","info": "#.into(),
            point(&time(4), 24, 10, Some(json!({"input_tokens":2,"output_tokens":1}))),
            point(&time(5), 2, 1, None),
            point(&time(6), 27, 11, None),
            r#"{"type":"response_item","payload":{"type":"tool_output"}}"#.into(),
            point(&time(7), 29, 13, None),
        ]);
        let result = collect(&fixture.0, today);
        assert_eq!(result.tokens, Some(Tokens::new(29, 13, 42)));
        assert_eq!(result.daily, [daily(today, 9, 5)]);
        assert!(result.error.is_none());
        assert!(result.coverage_note.as_deref().unwrap().contains("本地记录"));
    }

    #[test]
    fn first_snapshot_without_a_dated_baseline_is_not_attributed_wholesale() {
        let fixture = Fixture::new();
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        fixture.write("sessions/partial.jsonl", &[
            meta("partial", None), point(&timestamp(today, 12, 0), 10, 2, None),
            point(&timestamp(today, 13, 0), 12, 3, None),
        ]);
        fixture.write("sessions/new.jsonl", &[
            json!({"type":"session_meta","payload":{"id":"new","timestamp":timestamp(today, 12, 0)}}).to_string(),
            point(&timestamp(today, 13, 0), 4, 1, None),
        ]);
        let result = collect(&fixture.0, today);
        assert_eq!(result.tokens, Some(Tokens::new(16, 4, 20)));
        assert_eq!(result.daily, [daily(today, 6, 2)]);
        assert!(result.error.is_none());
        assert!(result.coverage_note.as_deref().unwrap().contains("调用日期"));
    }

    #[test]
    fn archive_and_forks_share_history_but_contribute_their_own_growth() {
        let fixture = Fixture::new();
        let one = point("a", 10, 2, None);
        let two = point("b", 15, 4, None);
        let parent = [meta("parent", None), one.clone(), two.clone(), point("c", 25, 7, None)];
        fixture.write("sessions/parent.jsonl", &parent);
        fixture.write("archived_sessions/duplicate.jsonl", &parent);
        fixture.write("sessions/copied-fork.jsonl", &[meta("copy", Some("parent")), point("rewritten", 10, 2, None), two, point("d", 18, 5, None)]);
        fixture.write("sessions/referenced-fork.jsonl", &[meta("reference", Some("parent")), point("e", 17, 7, Some(json!({"input_tokens":2,"output_tokens":3})))]);
        fixture.write("sessions/unrelated.jsonl", &[meta("independent", None), one]);
        assert_eq!(collect(&fixture.0, Local::now().date_naive()).tokens, Some(Tokens::new(40, 13, 53)));
    }

    #[test]
    fn repeated_partial_bad_and_empty_records_are_safe() {
        let fixture = Fixture::new();
        fixture.write("sessions/empty.jsonl", &[
            r#"{"type":"event_msg","payload":{"type":"token_count","info":null}}"#.into(),
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":10}}}}"#.into(),
            point("zero", 0, 0, None),
            r#"{"type":"event_msg","payload":{"type":"token_count","info": "#.into(),
        ]);
        let empty = collect(&fixture.0, Local::now().date_naive());
        assert!(empty.tokens.is_none());
        assert!(empty.daily.is_empty());
        assert!(empty.error.is_some());
        fixture.write("sessions/older.jsonl", &[
            meta("older", None), point("one", 10, 2, None), point("repeat", 10, 2, None),
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":14,"output_tokens":4}}}}"#.into(),
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":-2,"output_tokens":4,"total_tokens":18}}}}"#.into(),
            "bad line".into(),
        ]);
        assert_eq!(collect(&fixture.0, Local::now().date_naive()).tokens, Some(Tokens::new(14, 4, 18)));
    }

    #[test]
    fn fork_skips_missing_checkpoints_and_omits_unverified_history() {
        let fixture = Fixture::new();
        let first = point("a", 10, 2, None);
        let shared = point("c", 20, 6, None);
        fixture.write("sessions/source.jsonl", &[meta("source", None), first.clone(),
            point("b", 15, 4, None), shared.clone(), point("d", 25, 7, None)]);
        fixture.write("sessions/child.jsonl", &[meta("child", Some("source")), first.clone(),
            "corrupt".into(), shared.clone(), point("e", 23, 7, None)]);
        fixture.write("sessions/orphan.jsonl", &[meta("orphan", Some("removed")), first, shared]);
        let result = collect(&fixture.0, Local::now().date_naive());
        assert_eq!(result.tokens, Some(Tokens::new(28, 8, 36)));
        assert!(result.error.is_none());
        assert!(result.coverage_note.as_deref().unwrap().contains("本地记录"));
    }

    #[test]
    fn child_with_no_inherited_usage_counts_from_zero() {
        let fixture = Fixture::new();
        fixture.write("sessions/source.jsonl", &[meta("source", None)]);
        fixture.write("sessions/child.jsonl", &[meta("child", Some("source")),
            point("first", 10, 2, Some(json!({"input_tokens":10,"output_tokens":2})))]);
        assert_eq!(collect(&fixture.0, Local::now().date_naive()).tokens, Some(Tokens::new(10, 2, 12)));
    }
}
