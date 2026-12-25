use crate::{config::AppState, mail, model::MailAccount};
use std::{collections::HashMap, net::{Shutdown, TcpStream}, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};
use tauri::{Emitter, Manager};

pub struct WatchControl {
    pub cancelled: AtomicBool,
    pub socket: Mutex<Option<TcpStream>>,
    account: MailAccount,
}
impl WatchControl {
    fn new(account: MailAccount) -> Self { Self { cancelled: AtomicBool::new(false), socket: Mutex::new(None), account } }
    fn stop(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        if let Ok(socket) = self.socket.lock() { if let Some(socket) = socket.as_ref() { let _ = socket.shutdown(Shutdown::Both); } }
    }
}
fn same_connection(a: &MailAccount, b: &MailAccount) -> bool { a.email == b.email && a.host == b.host && a.port == b.port && a.security == b.security && a.username == b.username }

pub fn stop_accounts(state: &AppState, ids: &[String]) {
    if ids.is_empty() { return; }
    let mut watchers = state.mail_watchers.lock().unwrap_or_else(|error| error.into_inner());
    let mut delivery = state.mail_delivery.lock().unwrap_or_else(|error| error.into_inner());
    for id in ids {
        if let Some(watcher) = watchers.remove(id) { watcher.stop(); }
        delivery.remove(id);
    }
}

pub fn reconcile(app: &tauri::AppHandle, force_id: Option<&str>) {
    let state = app.state::<AppState>();
    let accounts = match state.config.lock() { Ok(config) => config.accounts.clone(), Err(_) => return };
    let mut watchers = match state.mail_watchers.lock() { Ok(watchers) => watchers, Err(_) => return };
    watchers.retain(|id, watcher| {
        let retain = force_id != Some(id.as_str()) && accounts.iter().any(|account| account.id == *id && same_connection(account, &watcher.account));
        if !retain { watcher.stop(); }
        retain
    });
    if let Ok(mut statuses) = state.mail_delivery.lock() { statuses.retain(|id, _| watchers.contains_key(id)); }
    for account in accounts {
        if watchers.contains_key(&account.id) { continue; }
        let control = Arc::new(WatchControl::new(account.clone())); watchers.insert(account.id.clone(), control.clone());
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || run(app, account, control));
    }
}
fn status(app: &tauri::AppHandle, id: &str, control: &Arc<WatchControl>, mode: &str) {
    if control.cancelled.load(Ordering::Relaxed) { return; }
    let state = app.state::<AppState>();
    let active = state.mail_watchers.lock().ok().is_some_and(|watchers| watchers.get(id).is_some_and(|current| Arc::ptr_eq(current, control)));
    if !active { return; }
    if let Ok(mut modes) = state.mail_delivery.lock() {
        if modes.get(id).is_some_and(|current| current == mode) { return; }
        modes.insert(id.into(), mode.into()); let _ = app.emit("mail-watch-status", modes.clone());
    };
}
fn pause(control: &WatchControl, duration: Duration) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline && !control.cancelled.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(200)); }
}
pub(crate) fn retry_delay(attempt: u32) -> Duration { Duration::from_secs((5u64.saturating_mul(1u64 << attempt.min(6))).min(300)) }
fn close_socket(control: &WatchControl) {
    if let Ok(mut socket) = control.socket.lock() { if let Some(socket) = socket.take() { let _ = socket.shutdown(Shutdown::Both); } }
}
fn wait_for_change<T: std::io::Read + std::io::Write + imap::extensions::idle::SetReadTimeout>(session: &mut imap::Session<T>, control: &WatchControl, notify: impl FnOnce()) -> imap::error::Result<imap::extensions::idle::WaitOutcome> {
    let mut idle = session.idle(); idle.timeout(Duration::from_secs(25 * 60)).keepalive(false);
    let result = idle.wait_while(|_| false);
    // The library clears the read timeout before returning; bound DONE as well.
    if let Ok(socket) = control.socket.lock() { if let Some(socket) = socket.as_ref() { let _ = socket.set_read_timeout(Some(Duration::from_secs(12))); } }
    if !control.cancelled.load(Ordering::Relaxed) && matches!(result, Ok(imap::extensions::idle::WaitOutcome::MailboxChanged)) { notify(); }
    drop(idle); result
}
fn run(app: tauri::AppHandle, account: MailAccount, control: Arc<WatchControl>) {
    let mut failures = 0;
    while !control.cancelled.load(Ordering::Relaxed) {
        if app.state::<AppState>().mail_auth_failed.lock().map(|blocked| blocked.contains(&account.id)).unwrap_or(true) { status(&app, &account.id, &control, "auth-error"); return; }
        status(&app, &account.id, &control, if failures == 0 { "connecting" } else { "reconnecting" });
        match mail::connect_monitored(&account, &control) {
            Ok(mut session) => {
                let supported = session.capabilities().map(|capabilities| capabilities.has_str("IDLE"));
                if matches!(supported, Ok(false)) { status(&app, &account.id, &control, "polling"); let _ = session.logout(); close_socket(&control); return; }
                if supported.is_ok() && session.examine("INBOX").is_ok() {
                    status(&app, &account.id, &control, "idle"); failures = 0;
                    let _ = app.emit("mail-changed", account.id.clone());
                    while !control.cancelled.load(Ordering::Relaxed) {
                        let result = wait_for_change(&mut session, &control, || { let _ = app.emit("mail-changed", account.id.clone()); });
                        if control.cancelled.load(Ordering::Relaxed) || result.is_err() { break; }
                    }
                }
                // Close this connection without risking another blocking protocol exchange.
                close_socket(&control);
            },
            Err(error) if error.starts_with("邮箱登录失败") || error.contains("密码或授权码") => {
                if !control.cancelled.load(Ordering::Relaxed) {
                    let state = app.state::<AppState>();
                    if let Ok(mut blocked) = state.mail_auth_failed.lock() {
                        if !control.cancelled.load(Ordering::Relaxed) { blocked.insert(account.id.clone()); }
                    }
                    status(&app, &account.id, &control, "auth-error");
                }
                close_socket(&control);
                return;
            },
            Err(_) => {},
        }
        close_socket(&control);
        if control.cancelled.load(Ordering::Relaxed) { return; }
        status(&app, &account.id, &control, "reconnecting");
        pause(&control, retry_delay(failures)); failures = failures.saturating_add(1);
    }
}
pub fn delivery(state: &AppState) -> HashMap<String, String> { state.mail_delivery.lock().map(|modes| modes.clone()).unwrap_or_default() }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn reconnect_backoff_is_bounded() { assert_eq!(retry_delay(0).as_secs(), 5); assert_eq!(retry_delay(1).as_secs(), 10); assert_eq!(retry_delay(20).as_secs(), 300); }
    #[test] fn idle_notification_triggers_refresh_without_polling() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap(); stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            stream.write_all(b"* OK IMAP ready\r\n").unwrap(); let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut idle_tag = String::new(); let mut commands = Vec::new();
            loop {
                let mut line = String::new(); if reader.read_line(&mut line).unwrap() == 0 { break; }
                commands.push(line.trim_end().to_string());
                if line.trim_end() == "DONE" { stream.write_all(format!("{idle_tag} OK IDLE complete\r\n").as_bytes()).unwrap(); break; }
                let (tag, command) = line.trim_end().split_once(' ').unwrap();
                if command == "IDLE" { idle_tag = tag.into(); stream.write_all(b"+ idling\r\n").unwrap(); std::thread::sleep(Duration::from_millis(20)); stream.write_all(b"* 3 EXISTS\r\n").unwrap(); }
                else { stream.write_all(format!("{tag} OK complete\r\n").as_bytes()).unwrap(); }
            }
            commands
        });
        let socket = TcpStream::connect(address).unwrap(); socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let control = WatchControl::new(MailAccount { id: "a".into(), name: "A".into(), email: "a@example.com".into(), host: "imap.example.com".into(), port: 993, security: "TLS".into(), username: "a@example.com".into(), status: "ready".into() });
        *control.socket.lock().unwrap() = Some(socket.try_clone().unwrap());
        let mut client = imap::Client::new(socket); client.read_greeting().unwrap(); let mut session = client.login("test", "test-only").unwrap();
        let mut notified = false;
        assert_eq!(wait_for_change(&mut session, &control, || notified = true).unwrap(), imap::extensions::idle::WaitOutcome::MailboxChanged);
        assert!(notified); let commands = server.join().unwrap(); assert!(commands.iter().any(|command| command.ends_with(" IDLE"))); assert_eq!(commands.last().unwrap(), "DONE"); assert!(!commands.iter().any(|command| command.contains("FETCH") || command.contains("SEARCH")));
    }
    #[test] fn cancelling_closes_only_the_watched_socket() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap(); let (mut server, _) = listener.accept().unwrap();
        server.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let control = WatchControl::new(MailAccount { id: "a".into(), name: "A".into(), email: "a@example.com".into(), host: "imap.example.com".into(), port: 993, security: "TLS".into(), username: "a@example.com".into(), status: "ready".into() });
        *control.socket.lock().unwrap() = Some(client); control.stop();
        assert!(control.cancelled.load(Ordering::Relaxed)); assert_eq!(server.read(&mut [0u8; 1]).unwrap(), 0);
    }
}
