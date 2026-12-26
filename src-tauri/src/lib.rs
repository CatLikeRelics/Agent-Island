mod autostart;
mod balance_history;
mod codex_usage;
mod config;
mod codex;
mod backup;
mod mail;
mod mail_watch;
mod memos;
mod mijia_power;
mod links;
mod update_installer;
mod github_update;
mod fullscreen;
mod model;
mod native;
mod peripherals;
mod quota;
mod quota_refresh;
mod secrets;
mod usage_stats;

use config::AppState;
use model::*;
use serde::Serialize;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

#[derive(Serialize)] #[serde(rename_all = "camelCase")]
struct Bootstrap { config: AppConfig, deepseek_configured: bool, codex_detected: Option<String>, codex_report: Option<codex::Report>, mijia_plug: mijia_power::PlugSummary, autostart_error: Option<String> }
#[tauri::command]
fn desktop_bootstrap(app: tauri::AppHandle, state: State<AppState>) -> Result<Bootstrap, String> {
    let saved = state.config.lock().map_err(|_| "配置不可用")?;
    let key = secrets::get("deepseek")?;
    let mut config = saved.clone();
    drop(saved);
    let matching_history = key.as_deref().zip(config.deepseek_history.as_ref())
        .is_some_and(|(key, history)| balance_history::credential_scope(key) == history.scope);
    if !matching_history {
        config.quota_cache.retain(|snapshot| snapshot.provider_id != "deepseek");
    }
    config.deepseek_history = None;
    let codex_report = state.codex.report();
    let codex_detected = codex_report.as_ref().and_then(|report| report.path.as_ref()).map(|path| path.to_string_lossy().into_owned());
    let autostart_error = if cfg!(windows) && config.settings.autostart {
        autostart::set_enabled(&app, true).err()
    } else {
        None
    };
    Ok(Bootstrap { config, deepseek_configured: key.is_some(), codex_detected, codex_report, mijia_plug: mijia_power::configuration(), autostart_error })
}
#[derive(Serialize)]
struct CodexTest { report: codex::Report, snapshot: Snapshot }

#[tauri::command]
async fn codex_retest(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<CodexTest, String> {
    let _guard = state.quota_lock.lock().await;
    let config = state.config.lock().map_err(|_| "配置不可用")?.clone();
    let (report, result) = tauri::async_runtime::spawn_blocking(move || quota_refresh::query_codex(&app, &config, true))
        .await.map_err(|_| "Codex 检测任务失败")?;
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let mut next = config.clone();
    let (snapshot, changed) = quota_refresh::update_codex_cache(&mut next, result);
    *state.recent_quota.lock().map_err(|_| "额度状态不可用")? = None;
    if changed {
        state.save(&next)?;
        *config = next;
    }
    Ok(CodexTest { report, snapshot })
}
#[tauri::command]
fn settings_save(app: tauri::AppHandle, window: tauri::WebviewWindow, state: State<AppState>, settings: Settings) -> Result<(), String> {
    settings.validate()?;
    autostart::set_enabled(&app, settings.autostart)?;
    window.set_always_on_top(settings.always_on_top).map_err(|_| "无法更新置顶设置")?;
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let mut next = config.clone();
    let previous = &config.settings;
    let memo_appearance_changed = previous.memo_enabled != settings.memo_enabled || previous.theme != settings.theme || previous.opacity != settings.opacity;
    next.settings = settings;
    state.save(&next)?;
    *config = next;
    let settings = config.settings.clone();
    drop(config);
    if memo_appearance_changed { memos::notify_settings(&app, &settings); }
    Ok(())
}
#[tauri::command]
fn dock_save(state: State<AppState>, dock: DockState) -> Result<(), String> {
    if !["none", "top", "left", "right"].contains(&dock.edge.as_str()) || dock.anchor.as_ref().is_some_and(|point| !point.x.is_finite() || !point.y.is_finite() || point.x.abs() > 100_000.0 || point.y.abs() > 100_000.0) { return Err("吸附位置无效".into()); }
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let mut next = config.clone(); next.dock = dock; state.save(&next)?; *config = next; Ok(())
}
#[tauri::command]
async fn codex_config_save(state: State<'_, AppState>, executable: String, home: String) -> Result<(), String> {
    if !executable.is_empty() && !codex::valid_manual_path(&executable) { return Err("请填写有效的 codex.exe 完整路径，或留空自动检测".into()); }
    if !home.is_empty() && !std::path::Path::new(&home).is_dir() { return Err("Codex 数据目录不存在".into()); }
    let _guard = state.quota_lock.lock().await;
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let mut next = config.clone();
    if config.codex_executable != executable || config.codex_home != home {
        next.quota_cache.retain(|snapshot| snapshot.provider_id != "codex");
        *state.recent_quota.lock().map_err(|_| "额度状态不可用")? = None;
    }
    next.codex_executable = executable;
    next.codex_home = home;
    state.save(&next)?;
    *config = next;
    Ok(())
}
#[tauri::command]
async fn deepseek_key_save(state: State<'_, AppState>, key: String) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() { return Err("请输入 DeepSeek API Key".into()); }
    if key.contains(['\r', '\n']) { return Err("API Key 格式无效".into()); }
    let _guard = state.quota_lock.lock().await;
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let changed = secrets::get("deepseek")?.as_deref() != Some(key);
    secrets::set("deepseek", key)?;
    quota_refresh::credential_updated(&state, &mut config, changed)
}
#[tauri::command]
async fn deepseek_key_delete(state: State<'_, AppState>) -> Result<(), String> {
    let _guard = state.quota_lock.lock().await;
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    secrets::delete("deepseek")?;
    quota_refresh::credential_updated(&state, &mut config, true)
}

#[tauri::command]
async fn quota_refresh(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<Vec<Snapshot>, String> {
    let result = quota_refresh::refresh(&app, &state).await?;
    Ok(vec![result.codex, result.deepseek])
}

#[tauri::command]
async fn mail_test(state: State<'_, AppState>, account: MailAccount, password: Option<String>) -> Result<(), String> {
    let _guard = state.mail_lock.lock().await;
    let id = account.id.clone();
    tauri::async_runtime::spawn_blocking(move || mail::test(&account, password.as_deref())).await.map_err(|_| "邮箱测试任务失败")??;
    state.mail_auth_failed.lock().map_err(|_| "邮箱状态不可用")?.remove(&id); Ok(())
}
#[tauri::command]
fn mail_save(app: tauri::AppHandle, state: State<AppState>, mut account: MailAccount, password: Option<String>) -> Result<MailAccount, String> {
    account.name = account.name.trim().into(); account.email = account.email.trim().into(); account.host = account.host.trim().into();
    if account.username.trim().is_empty() { account.username = account.email.clone(); }
    account.validate()?;
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    if config.accounts.iter().any(|existing| existing.id != account.id && existing.same_identity(&account)) { return Err("这个邮箱连接已添加，请编辑现有账号".into()); }
    let secret_id = format!("mail:{}", account.id);
    if let Some(password) = password.filter(|value| !value.is_empty()) { secrets::set(&secret_id, &password)?; }
    else if secrets::get(&secret_id)?.is_none() { return Err("新账号需要填写邮箱密码或授权码".into()); }
    let mut next = config.clone();
    if let Some(existing) = next.accounts.iter_mut().find(|existing| existing.id == account.id) { *existing = account.clone(); } else { next.accounts.push(account.clone()); }
    state.save(&next)?; *config = next;
    state.mail_auth_failed.lock().map_err(|_| "邮箱状态不可用")?.remove(&account.id);
    drop(config); mail_watch::reconcile(&app, Some(&account.id));
    Ok(account)
}
#[tauri::command]
fn mail_delete(app: tauri::AppHandle, state: State<AppState>, id: String) -> Result<(), String> {
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    if !config.accounts.iter().any(|account| account.id == id) { return Err("邮箱账号不存在".into()); }
    secrets::delete(&format!("mail:{id}"))?;
    let mut next = config.clone(); next.accounts.retain(|account| account.id != id); state.save(&next)?; *config = next;
    state.messages.lock().map_err(|_| "邮件缓存不可用")?.retain(|message| message.account_id != id);
    drop(config); mail_watch::reconcile(&app, None); Ok(())
}
#[derive(Serialize)] #[serde(rename_all = "camelCase")]
struct MailSync { accounts: Vec<MailAccount>, messages: Vec<MailMessage>, errors: Vec<String>, delivery_modes: std::collections::HashMap<String, String> }
#[tauri::command]
async fn mail_refresh(state: State<'_, AppState>) -> Result<MailSync, String> {
    let _guard = state.mail_lock.lock().await;
    let accounts = state.config.lock().map_err(|_| "配置不可用")?.accounts.clone();
    let concurrency = Arc::new(tokio::sync::Semaphore::new(3)); let mut tasks = Vec::new();
    for account in &accounts {
        let blocked = state.mail_auth_failed.lock().map_err(|_| "邮箱状态不可用")?.contains(&account.id);
        let account = account.clone(); let permits = concurrency.clone();
        tasks.push(tauri::async_runtime::spawn(async move {
            let _permit = permits.acquire_owned().await.map_err(|_| "同步任务已取消".to_string())?;
            let id = account.id.clone();
            let result = tauri::async_runtime::spawn_blocking(move || if blocked { Err("邮箱登录失败，请更新密码／授权码后重试".into()) } else { mail::fetch(&account) }).await.map_err(|_| "邮件同步任务失败".to_string())?;
            Ok::<_, String>((id, result))
        }));
    }
    let mut outcomes = Vec::new();
    for task in tasks { outcomes.push(task.await.map_err(|_| "邮箱同步任务失败")??); }
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let mut messages = state.messages.lock().map_err(|_| "邮件缓存不可用")?;
    let mut errors = Vec::new(); let mut statuses = Vec::new();
    for (id, outcome) in outcomes {
        let original = accounts.iter().find(|account| account.id == id);
        let current = config.accounts.iter().find(|account| account.id == id);
        if !matches!((original, current), (Some(a), Some(b)) if a.host == b.host && a.port == b.port && a.email == b.email && a.username == b.username && a.security == b.security) { continue; }
        match outcome {
            Ok(incoming) => { messages.retain(|message| message.account_id != id); messages.extend(incoming); statuses.push((id, "ready")); },
            Err(error) => { if error.starts_with("邮箱登录失败") { state.mail_auth_failed.lock().map_err(|_| "邮箱状态不可用")?.insert(id.clone()); } let name = accounts.iter().find(|account| account.id == id).map(|account| account.name.as_str()).unwrap_or("邮箱"); errors.push(format!("{name}：{error}")); statuses.push((id, "error")); },
        }
    }
    // An account may have been deleted or edited while a network request was pending.
    messages.retain(|message| config.accounts.iter().any(|account| account.id == message.account_id));
    for (id, status) in statuses { if let Some(account) = config.accounts.iter_mut().find(|account| account.id == id) { account.status = status.into(); } }
    Ok(MailSync { accounts: config.accounts.clone(), messages: messages.clone(), errors, delivery_modes: mail_watch::delivery(&state) })
}
#[tauri::command]
async fn mail_set_read(state: State<'_, AppState>, id: String, read: bool) -> Result<(), String> {
    let _guard = state.mail_lock.lock().await;
    let account_id = state.messages.lock().map_err(|_| "邮件缓存不可用")?.iter().find(|message| message.id == id).map(|message| message.account_id.clone()).ok_or("邮件不在当前收件箱中，请先刷新")?;
    let account = state.config.lock().map_err(|_| "配置不可用")?.accounts.iter().find(|account| account.id == account_id).cloned().ok_or("邮箱账号不存在")?;
    let task_id = id.clone();
    tauri::async_runtime::spawn_blocking(move || mail::set_read(&account, &task_id, read)).await.map_err(|_| "邮件标记任务失败")??;
    if let Some(message) = state.messages.lock().map_err(|_| "邮件缓存不可用")?.iter_mut().find(|message| message.id == id) { message.read = read; }
    Ok(())
}

#[derive(Serialize)] #[serde(rename_all = "camelCase")]
struct MailReadAll { account_ids: Vec<String>, count: usize, errors: Vec<String> }
#[tauri::command]
async fn mail_mark_all_read(state: State<'_, AppState>, account_id: Option<String>) -> Result<MailReadAll, String> {
    let _guard = state.mail_lock.lock().await;
    let accounts: Vec<_> = state.config.lock().map_err(|_| "配置不可用")?.accounts.iter().filter(|account| account_id.as_ref().is_none_or(|id| id == &account.id)).cloned().collect();
    if accounts.is_empty() { return Err("没有可用的邮箱账号".into()); }
    let mut result = MailReadAll { account_ids: vec![], count: 0, errors: vec![] };
    for account in accounts {
        let id = account.id.clone(); let name = account.name.clone();
        match tauri::async_runtime::spawn_blocking(move || mail::mark_all_read(&account)).await.map_err(|_| "邮件标记任务失败")? {
            Ok(count) => {
                result.count += count; result.account_ids.push(id.clone());
                for message in state.messages.lock().map_err(|_| "邮件缓存不可用")?.iter_mut().filter(|message| message.account_id == id) { message.read = true; }
            },
            Err(error) => result.errors.push(format!("{name}：{error}")),
        }
    }
    Ok(result)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|arg| arg == "--peripherals") {
                native::action(app, "peripherals");
            } else {
                native::show(app);
                let _ = app.emit("native-action", "show");
            }
        }))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .manage(update_installer::UpdateProgressState::default())
        .invoke_handler(tauri::generate_handler![desktop_bootstrap, settings_save, memos::memo_summaries, memos::memo_open, memos::memo_init, memos::memo_search, memos::memo_read, memos::memo_save, memos::memo_delete, memos::memo_reorder, memos::memo_window_action, dock_save, codex_config_save, codex_retest, deepseek_key_save, deepseek_key_delete, quota_refresh, mijia_power::mijia_power_read, mijia_power::mijia_power_configure, mijia_power::mijia_power_diagnostics, mail_test, mail_save, mail_delete, mail_refresh, mail_set_read, mail_mark_all_read, backup::backup_summary, backup::backup_export, backup::backup_pick, backup::backup_preview, backup::backup_apply, backup::backup_cancel, links::open_mail_link, native::native_mail_mode, native::native_auto_hide, native::native_pointer, native::native_bounds, native::native_cursor_events, native::native_show, native::native_context_menu, usage_stats::usage_stats_open, usage_stats::usage_stats_read, usage_stats::usage_stats_appearance, usage_stats::usage_stats_window_action, peripherals::peripherals_open, peripherals::peripherals_window_action, peripherals::peripherals_state, peripherals::peripherals_display_save, peripherals::peripherals_device_save, github_update::github_update_settings, github_update::github_update_check, github_update::github_update_install, update_installer::update_progress_subscribe])
        .setup(|app| {
            let path = app.path().app_data_dir()?.join("config.json"); let state = AppState::new(path);
            let always_on_top = state.config.lock().unwrap().settings.always_on_top;
            app.manage(state);
            peripherals::monitor_worker(app.handle().clone());
            mail_watch::reconcile(app.handle(), None);
            if let Some(window) = app.get_webview_window("main") { window.set_always_on_top(always_on_top)?; }
            let menu = native::menu(app.handle())?;
            tauri::tray::TrayIconBuilder::new().tooltip("Agent Island").icon(app.default_window_icon().expect("app icon").clone()).menu(&menu).show_menu_on_left_click(false)
                .on_menu_event(|app, event| native::action(app, event.id.as_ref()))
                .on_tray_icon_event(|tray, event| { if matches!(event, tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, button_state: tauri::tray::MouseButtonState::Up, .. }) { native::action(tray.app_handle(), "show"); } })
                .build(app)?;
            if std::env::args().any(|arg| arg == "--peripherals") { native::action(app.handle(), "peripherals"); }
            #[cfg(windows)]
            github_update::check_on_startup(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Agent Island could not start");
}
