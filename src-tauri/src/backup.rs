use crate::{config::AppState, mail_watch, model::{AppConfig, DisplaySettings, MailAccount, Settings}, secrets};
use aes_gcm::{aead::{AeadInPlace, KeyInit}, Aes256Gcm, Nonce, Tag};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewWindow};
use zeroize::Zeroizing;

const MAGIC: &[u8] = b"AIBACKUP";
const VERSION: u8 = 1;
const HEADER_LEN: usize = MAGIC.len() + 1 + 16 + 12;
const TAG_LEN: usize = 16;
const MAX_FILE: usize = 1024 * 1024;
const SESSION_TTL: Duration = Duration::from_secs(300);
const INVALID_PASSWORD: &str = "备份密码不正确，或文件已损坏。";
type Secret = Zeroizing<String>;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PortableSettings {
    theme: String,
    display: DisplaySettings,
    detail_trigger: String,
    refresh_seconds: u64,
    mail_refresh_seconds: u64,
    always_on_top: bool,
    auto_collapse: bool,
    hide_in_fullscreen: bool,
    opacity: u8,
}

impl From<&Settings> for PortableSettings {
    fn from(value: &Settings) -> Self {
        Self {
            theme: value.theme.clone(),
            display: value.display.clone(),
            detail_trigger: value.detail_trigger.clone(),
            refresh_seconds: value.refresh_seconds,
            mail_refresh_seconds: value.mail_refresh_seconds,
            always_on_top: value.always_on_top,
            auto_collapse: value.auto_collapse,
            hide_in_fullscreen: value.hide_in_fullscreen,
            opacity: value.opacity,
        }
    }
}

impl PortableSettings {
    fn restore(&self, autostart: bool) -> Settings {
        Settings {
            theme: self.theme.clone(),
            display: self.display.clone(),
            detail_trigger: self.detail_trigger.clone(),
            refresh_seconds: self.refresh_seconds,
            mail_refresh_seconds: self.mail_refresh_seconds,
            always_on_top: self.always_on_top,
            auto_collapse: self.auto_collapse,
            hide_in_fullscreen: self.hide_in_fullscreen,
            opacity: self.opacity,
            memo_enabled: false,
            autostart,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupMailbox {
    name: String,
    email: String,
    host: String,
    port: u16,
    security: String,
    username: String,
    secret: Option<Secret>,
}

impl BackupMailbox {
    fn account(&self, id: String) -> MailAccount {
        MailAccount {
            id, name: self.name.clone(), email: self.email.clone(), host: self.host.clone(),
            port: self.port, security: self.security.clone(), username: self.username.clone(), status: "pending".into(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupData {
    settings: Option<PortableSettings>,
    deepseek: Option<Secret>,
    accounts: Vec<BackupMailbox>,
}

impl BackupData {
    fn validate(&self) -> Result<(), String> {
        if self.accounts.len() > 256 { return Err("备份中的邮箱数量过多。".into()); }
        if let Some(settings) = &self.settings { settings.restore(false).validate()?; }
        if let Some(secret) = &self.deepseek { validate_secret(secret)?; }
        let mut previous = Vec::<MailAccount>::new();
        for item in &self.accounts {
            let account = item.account("backup".into());
            account.validate()?;
            if [account.email.as_str(), &account.host, &account.username].iter().any(|value| value.len() > 512 || value.chars().any(char::is_control)) {
                return Err("备份中的邮箱连接参数无效。".into());
            }
            if previous.iter().any(|other| other.same_identity(&account)) {
                return Err("备份中含有重复的邮箱连接。".into());
            }
            if let Some(secret) = &item.secret { validate_secret(secret)?; }
            previous.push(account);
        }
        Ok(())
    }
}

fn validate_secret(secret: &str) -> Result<(), String> {
    if secret.is_empty() || secret.encode_utf16().count() > 1280 || secret.contains(['\0', '\r', '\n']) {
        return Err("备份中有格式无效的凭据。".into());
    }
    Ok(())
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| "无法生成安全随机数")?;
    Ok(bytes)
}

fn token() -> Result<String, String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    Ok(URL_SAFE_NO_PAD.encode(random::<18>()?))
}

fn cipher(password: &str, salt: &[u8]) -> Result<Aes256Gcm, String> {
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|_| "备份加密参数无效")?;
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|_| "无法派生备份密钥")?;
    Ok(Aes256Gcm::new((&*key).into()))
}

fn encrypt(data: &BackupData, password: &str) -> Result<Vec<u8>, String> {
    data.validate()?;
    let salt = random::<16>()?;
    let nonce = random::<12>()?;
    let mut output = Vec::new();
    output.extend_from_slice(MAGIC);
    output.push(VERSION);
    output.extend_from_slice(&salt);
    output.extend_from_slice(&nonce);
    let mut message = Zeroizing::new(serde_json::to_vec(data).map_err(|_| "无法编码备份")?);
    if message.len() + HEADER_LEN + TAG_LEN > MAX_FILE { return Err("备份文件过大。".into()); }
    let tag = cipher(password, &salt)?.encrypt_in_place_detached(Nonce::from_slice(&nonce), &output, &mut message)
        .map_err(|_| "无法加密备份")?;
    output.extend_from_slice(&message);
    output.extend_from_slice(&tag);
    Ok(output)
}

fn validate_header(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < HEADER_LEN + TAG_LEN || bytes.len() > MAX_FILE || !bytes.starts_with(MAGIC) {
        return Err("请选择有效的 Agent Island 备份文件。".into());
    }
    if bytes[MAGIC.len()] != VERSION { return Err("不支持此备份版本，请更新 Agent Island。".into()); }
    Ok(())
}

fn decrypt(bytes: &[u8], password: &str) -> Result<BackupData, String> {
    validate_header(bytes)?;
    let salt_start = MAGIC.len() + 1;
    let nonce_start = salt_start + 16;
    let tag_start = bytes.len() - TAG_LEN;
    let mut message = Zeroizing::new(bytes[HEADER_LEN..tag_start].to_vec());
    cipher(password, &bytes[salt_start..nonce_start])?.decrypt_in_place_detached(
        Nonce::from_slice(&bytes[nonce_start..HEADER_LEN]), &bytes[..HEADER_LEN], &mut message, Tag::from_slice(&bytes[tag_start..]),
    ).map_err(|_| INVALID_PASSWORD)?;
    let data: BackupData = serde_json::from_slice(&message).map_err(|_| "备份内容格式无效")?;
    data.validate()?;
    Ok(data)
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path).map_err(|_| "无法读取备份文件")?.take((MAX_FILE + 1) as u64)
        .read_to_end(&mut bytes).map_err(|_| "无法读取备份文件")?;
    validate_header(&bytes)?;
    Ok(bytes)
}

fn save_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("备份文件位置无效")?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|_| "无法创建备份文件")?;
    file.write_all(bytes).and_then(|_| file.as_file().sync_all()).map_err(|_| "无法写入备份文件")?;
    file.persist(path).map_err(|_| "无法保存备份文件")?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummary {
    id: String, name: String, email: String, host: String, has_secret: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummary { deepseek: bool, accounts: Vec<AccountSummary> }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportSelection { settings: bool, deepseek: bool, accounts: Vec<String> }

#[derive(Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportMailbox {
    index: usize, name: String, email: String, host: String, username: String, port: u16, security: String,
    has_secret: bool, existing_id: Option<String>, existing_name: Option<String>, existing_has_secret: bool,
}

#[derive(Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    operation_id: String, settings: bool, deepseek: bool, deepseek_conflict: bool, accounts: Vec<ImportMailbox>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedFile { operation_id: String, name: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    settings: Settings, accounts: Vec<MailAccount>, deepseek_configured: bool, updated_accounts: Vec<String>, deepseek_changed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportSelection { settings: bool, deepseek: bool, overwrite_deepseek: bool, accounts: Vec<AccountChoice> }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AccountChoice { index: usize, overwrite: bool }

struct Session {
    id: String,
    created: Instant,
    bytes: Vec<u8>,
    preview: Option<(BackupData, ImportSummary)>,
}

#[derive(Default)]
pub struct Sessions {
    current: Mutex<Option<Session>>,
    operation: tokio::sync::Mutex<()>,
}

impl Sessions {
    fn cancel(&self, id: &str) {
        if let Ok(mut current) = self.current.lock() {
            if current.as_ref().is_some_and(|entry| entry.id == id) { *current = None; }
        }
    }
}

fn get_session<'a>(entry: &'a mut Option<Session>, id: &str) -> Result<&'a mut Session, String> {
    if entry.as_ref().is_some_and(|session| session.created.elapsed() >= SESSION_TTL) { *entry = None; }
    entry.as_mut().filter(|session| session.id == id).ok_or_else(|| "导入预览已过期，请重新选择备份文件。".into())
}

fn summary(
    config: &AppConfig,
    data: &BackupData,
    id: &str,
    read_secret: impl Fn(&str) -> Result<Option<Secret>, String>,
) -> Result<ImportSummary, String> {
    let accounts = data.accounts.iter().enumerate().map(|(index, mailbox)| {
        let incoming = mailbox.account("backup".into());
        let existing = config.accounts.iter().find(|account| account.same_identity(&incoming));
        let existing_has_secret = match existing {
            Some(account) => read_secret(&format!("mail:{}", account.id))?.is_some(),
            None => false,
        };
        Ok(ImportMailbox {
            index, name: incoming.name, email: incoming.email, host: incoming.host, username: incoming.username,
            port: incoming.port, security: incoming.security, has_secret: mailbox.secret.is_some(),
            existing_id: existing.map(|account| account.id.clone()), existing_name: existing.map(|account| account.name.clone()),
            existing_has_secret,
        })
    }).collect::<Result<_, String>>()?;
    Ok(ImportSummary {
        operation_id: id.into(), settings: data.settings.is_some(), deepseek: data.deepseek.is_some(),
        deepseek_conflict: data.deepseek.is_some() && read_secret("deepseek")?.is_some(), accounts,
    })
}

fn read_secret(key: &str) -> Result<Option<Secret>, String> {
    secrets::get(key).map(|value| value.map(Zeroizing::new))
}

#[tauri::command]
pub fn backup_summary(state: State<AppState>) -> Result<ExportSummary, String> {
    let config = state.config.lock().map_err(|_| "配置不可用")?;
    let accounts = config.accounts.iter().map(|account| {
        Ok(AccountSummary {
            id: account.id.clone(), name: account.name.clone(), email: account.email.clone(), host: account.host.clone(),
            has_secret: read_secret(&format!("mail:{}", account.id))?.is_some(),
        })
    }).collect::<Result<_, String>>()?;
    Ok(ExportSummary { deepseek: read_secret("deepseek")?.is_some(), accounts })
}

fn collect_export(state: &AppState, selection: ExportSelection) -> Result<BackupData, String> {
    let config = state.config.lock().map_err(|_| "配置不可用")?;
    let mut seen = HashSet::new();
    let mut accounts = Vec::new();
    for id in selection.accounts {
        if !seen.insert(id.clone()) { return Err("导出选择中含有重复账号。".into()); }
        let account = config.accounts.iter().find(|account| account.id == id).ok_or("所选邮箱已经移除，请重新选择。")?;
        accounts.push(BackupMailbox {
            name: account.name.clone(), email: account.email.clone(), host: account.host.clone(), port: account.port,
            security: account.security.clone(), username: account.username.clone(), secret: read_secret(&format!("mail:{id}"))?,
        });
    }
    let deepseek = if selection.deepseek { Some(read_secret("deepseek")?.ok_or("DeepSeek 密钥已移除，请重新选择。")?) } else { None };
    let settings = selection.settings.then(|| PortableSettings::from(&config.settings));
    if settings.is_none() && deepseek.is_none() && accounts.is_empty() { return Err("请至少选择一项备份内容。".into()); }
    Ok(BackupData { settings, deepseek, accounts })
}

#[cfg(windows)]
fn choose_file(window: &WebviewWindow, save: bool) -> Result<Option<std::path::PathBuf>, String> {
    let dialog = rfd::FileDialog::new().set_parent(window).add_filter("Agent Island 加密备份", &["aibackup"]);
    if save {
        let path = dialog.set_title("导出加密备份")
            .set_file_name(format!("Agent-Island-{}.aibackup", chrono::Local::now().format("%Y-%m-%d")))
            .save_file();
        if path.as_ref().is_some_and(|path| !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("aibackup"))) {
            return Err("备份文件名须以 .aibackup 结尾。".into());
        }
        Ok(path)
    } else {
        Ok(dialog.set_title("选择要导入的加密备份").pick_file())
    }
}

#[cfg(not(windows))]
fn choose_file(_: &WebviewWindow, _: bool) -> Result<Option<std::path::PathBuf>, String> {
    Err("加密迁移仅支持 Windows 桌面版。".into())
}

#[tauri::command]
pub async fn backup_export(
    window: WebviewWindow, state: State<'_, AppState>, selection: ExportSelection, password: String,
) -> Result<bool, String> {
    let password = Zeroizing::new(password);
    if password.chars().count() < 12 || password.chars().count() > 256 || password.trim().is_empty() {
        return Err("请使用 12–256 个字符的备份密码。".into());
    }
    let _guard = state.backup.operation.lock().await;
    let data = collect_export(&state, selection)?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = choose_file(&window, true)? else { return Ok(false) };
        save_file(&path, &encrypt(&data, &password)?)?;
        Ok(true)
    }).await.map_err(|_| "导出任务未完成")?
}

#[tauri::command]
pub async fn backup_pick(window: WebviewWindow, app: tauri::AppHandle, state: State<'_, AppState>) -> Result<Option<PickedFile>, String> {
    let _guard = state.backup.operation.lock().await;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = choose_file(&window, false)? else { return Ok::<_, String>(None) };
        let name = path.file_name().ok_or("备份文件名无效")?.to_string_lossy().into_owned();
        Ok(Some((name, read_file(&path)?)))
    }).await.map_err(|_| "读取备份的任务未完成")??;
    let Some((name, bytes)) = picked else { return Ok(None) };
    let operation_id = token()?;
    *state.backup.current.lock().map_err(|_| "导入状态不可用")? = Some(Session {
        id: operation_id.clone(), created: Instant::now(), bytes, preview: None,
    });
    let expired = operation_id.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SESSION_TTL).await;
        app.state::<AppState>().backup.cancel(&expired);
    });
    Ok(Some(PickedFile { operation_id, name }))
}

#[tauri::command]
pub async fn backup_preview(state: State<'_, AppState>, operation_id: String, password: String) -> Result<ImportSummary, String> {
    let password = Zeroizing::new(password);
    if password.is_empty() || password.len() > 1024 { return Err("请输入备份密码。".into()); }
    let _guard = state.backup.operation.lock().await;
    let bytes = {
        let mut current = state.backup.current.lock().map_err(|_| "导入状态不可用")?;
        let session = get_session(&mut current, &operation_id)?;
        session.preview = None;
        session.bytes.clone()
    };
    let data = tauri::async_runtime::spawn_blocking(move || decrypt(&bytes, &password))
        .await.map_err(|_| "解密任务未完成")??;
    let preview = {
        let config = state.config.lock().map_err(|_| "配置不可用")?;
        summary(&config, &data, &operation_id, read_secret)?
    };
    let mut current = state.backup.current.lock().map_err(|_| "导入状态不可用")?;
    get_session(&mut current, &operation_id)?.preview = Some((data, preview.clone()));
    Ok(preview)
}

#[tauri::command]
pub fn backup_cancel(state: State<AppState>, operation_id: String) { state.backup.cancel(&operation_id); }

struct SecretChange { key: String, before: Option<Secret>, after: Secret }

fn write_changes(
    changes: &[SecretChange],
    write: impl Fn(&str, Option<&str>) -> Result<(), String>,
    commit: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let mut attempts = 0;
    let outcome = (|| {
        for change in changes {
            attempts += 1;
            write(&change.key, Some(&change.after))?;
        }
        commit()
    })();
    if let Err(error) = outcome {
        let mut restore_failed = false;
        for change in changes[..attempts].iter().rev() {
            restore_failed |= write(&change.key, change.before.as_ref().map(|secret| secret.as_str())).is_err();
        }
        return Err(if restore_failed { format!("{error} 部分 Windows 凭据未能恢复，请检查连接设置。") } else { error });
    }
    Ok(())
}

fn write_secret(key: &str, secret: Option<&str>) -> Result<(), String> {
    match secret { Some(value) => secrets::set(key, value), None => secrets::delete(key) }
}

struct ImportPlan {
    next: AppConfig,
    changes: Vec<SecretChange>,
    updated_accounts: Vec<String>,
    deepseek_configured: bool,
    deepseek_changed: bool,
}

fn plan_import(
    config: &AppConfig, data: &BackupData, preview: &ImportSummary, selection: ImportSelection,
    read_secret: impl Fn(&str) -> Result<Option<Secret>, String>,
) -> Result<ImportPlan, String> {
    if summary(config, data, &preview.operation_id, &read_secret)? != *preview {
        return Err("本机账号配置已变化，请重新解锁备份并查看导入预览。".into());
    }
    let mut next = config.clone();
    let mut changes = Vec::new();
    let mut updated_accounts = Vec::new();
    if selection.settings {
        next.settings = data.settings.as_ref().ok_or("备份没有应用设置")?.restore(config.settings.autostart);
        next.settings.memo_enabled = config.settings.memo_enabled;
    }
    if selection.deepseek {
        let after = data.deepseek.as_ref().ok_or("备份没有 DeepSeek 密钥")?.clone();
        let before = read_secret("deepseek")?;
        if before.is_some() && !selection.overwrite_deepseek { return Err("请选择是否覆盖现有 DeepSeek 密钥。".into()); }
        changes.push(SecretChange { key: "deepseek".into(), before, after });
        crate::quota_refresh::clear_deepseek_cache(&mut next);
    }
    let deepseek_configured = selection.deepseek || read_secret("deepseek")?.is_some();
    let mut seen = HashSet::new();
    for AccountChoice { index, overwrite } in selection.accounts {
        let mailbox = data.accounts.get(index).ok_or("无效的邮箱选择")?;
        if !seen.insert(index) { return Err("导入选择中含有重复账号。".into()); }
        let existing_id = &preview.accounts[index].existing_id;
        let id = if let Some(id) = existing_id {
            if !overwrite { return Err("请选择是否覆盖重复的邮箱连接。".into()); }
            id.clone()
        } else {
            let id = format!("backup-{}", token()?.replace('_', "x"));
            if next.accounts.iter().any(|account| account.id == id) || read_secret(&format!("mail:{id}"))?.is_some() {
                return Err("无法分配邮箱 ID，请重新导入。".into());
            }
            id
        };
        let mut account = mailbox.account(id.clone());
        if account.username.trim().is_empty() { account.username = account.email.clone(); }
        if let Some(secret) = &mailbox.secret {
            let key = format!("mail:{id}");
            changes.push(SecretChange { before: read_secret(&key)?, key, after: secret.clone() });
        }
        if let Some(existing) = next.accounts.iter_mut().find(|entry| entry.id == id) {
            *existing = account;
        } else {
            next.accounts.push(account);
        }
        updated_accounts.push(id);
    }
    if !selection.settings && !selection.deepseek && updated_accounts.is_empty() { return Err("请至少选择一项导入内容。".into()); }
    Ok(ImportPlan { next, changes, updated_accounts, deepseek_configured, deepseek_changed: selection.deepseek })
}

fn apply(
    state: &AppState, window: &WebviewWindow, data: &BackupData, preview: &ImportSummary, selection: ImportSelection,
) -> Result<ImportResult, String> {
    let mut config = state.config.lock().map_err(|_| "配置不可用")?;
    let ImportPlan { next, changes, updated_accounts, deepseek_configured, deepseek_changed } =
        plan_import(&config, data, preview, selection, read_secret)?;
    let old_topmost = config.settings.always_on_top;
    let new_topmost = next.settings.always_on_top;
    mail_watch::stop_accounts(state, &updated_accounts);
    write_changes(&changes, write_secret, || {
        if old_topmost != new_topmost { window.set_always_on_top(new_topmost).map_err(|_| "无法应用置顶设置")?; }
        if let Err(error) = state.save(&next) {
            if old_topmost != new_topmost { let _ = window.set_always_on_top(old_topmost); }
            return Err(error);
        }
        Ok(())
    })?;
    *config = next;
    if deepseek_changed { crate::quota_refresh::reset_deepseek_refresh(state); }
    if !updated_accounts.is_empty() {
        state.mail_auth_failed.lock().unwrap_or_else(|error| error.into_inner()).retain(|id| !updated_accounts.contains(id));
        state.messages.lock().unwrap_or_else(|error| error.into_inner()).retain(|message| !updated_accounts.contains(&message.account_id));
    }
    Ok(ImportResult {
        settings: config.settings.clone(), accounts: config.accounts.clone(), deepseek_configured,
        updated_accounts, deepseek_changed,
    })
}

#[tauri::command]
pub async fn backup_apply(
    app: tauri::AppHandle, window: WebviewWindow, state: State<'_, AppState>, operation_id: String, selection: ImportSelection,
) -> Result<ImportResult, String> {
    let _operation = state.backup.operation.lock().await;
    let _quota = state.quota_lock.lock().await;
    let _mail = state.mail_lock.lock().await;
    let (data, preview) = {
        let mut current = state.backup.current.lock().map_err(|_| "导入状态不可用")?;
        get_session(&mut current, &operation_id)?.preview.take().ok_or("请先解锁并预览备份")?
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let result = apply(&state, &window, &data, &preview, selection);
        // Restart only watchers that were stopped, including on rollback.
        mail_watch::reconcile(&app, None);
        result
    }).await.map_err(|_| "导入任务未完成")?;
    if result.is_ok() { state.backup.cancel(&operation_id); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};

    const KEY: &str = "synthetic-deepseek-api-key";
    const CODE: &str = "synthetic-email-authorization";

    fn mailbox(email: &str, secret: Option<&str>) -> BackupMailbox {
        BackupMailbox {
            name: "邮件帐号".into(), email: email.into(), host: "imap.example.com".into(), port: 993, security: "TLS".into(),
            username: email.into(), secret: secret.map(|value| Zeroizing::new(value.into())),
        }
    }

    #[test]
    fn portable_file_round_trips_and_authenticates_header_and_ciphertext() {
        let password = "自设备份密码-2026-示例";
        let mut config = AppConfig::default();
        config.settings.autostart = true;
        config.settings.theme = "gradient".into();
        config.settings.display.dock.title_size = 16;
        config.settings.display.usage = crate::model::UsageFontSettings {
            scale: 145, title_size: 24, body_size: 21, meta_size: 17,
        };
        config.codex_executable = "private-machine-path".into();
        let data = BackupData { settings: Some((&config.settings).into()), deepseek: Some(Zeroizing::new(KEY.into())), accounts: vec![mailbox("a@example.com", Some(CODE))] };
        let bytes = encrypt(&data, password).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.aibackup");
        save_file(&path, &bytes).unwrap();
        save_file(&path, &bytes).unwrap();
        let bytes = read_file(&path).unwrap();
        for secret in [KEY, CODE, password, "a@example.com"] {
            assert!(!bytes.windows(secret.len()).any(|piece| piece == secret.as_bytes()));
        }
        let restored = decrypt(&bytes, password).unwrap();
        assert_eq!(restored.settings.as_ref().unwrap().theme, "gradient");
        assert_eq!(restored.settings.as_ref().unwrap().display.dock.title_size, 16);
        assert_eq!(restored.settings.as_ref().unwrap().display.usage, config.settings.display.usage);
        assert_eq!(restored.deepseek.as_ref().map(|value| value.as_str()), Some(KEY));
        assert_eq!(restored.accounts[0].secret.as_ref().map(|value| value.as_str()), Some(CODE));
        assert_eq!(decrypt(&bytes, "wrong password").err().as_deref(), Some(INVALID_PASSWORD));
        for offset in [HEADER_LEN - 1, HEADER_LEN, bytes.len() - 1] {
            let mut tampered = bytes.clone();
            tampered[offset] ^= 1;
            assert_eq!(decrypt(&tampered, password).err().as_deref(), Some(INVALID_PASSWORD));
        }
        let second = encrypt(&data, password).unwrap();
        assert_ne!(bytes[..HEADER_LEN], second[..HEADER_LEN]);
        let mut incompatible = bytes;
        incompatible[MAGIC.len()] = VERSION + 1;
        assert!(validate_header(&incompatible).unwrap_err().contains("版本"));
    }

    #[test]
    fn portable_v1_settings_from_0_4_0_gain_usage_font_defaults() {
        let settings = PortableSettings::from(&Settings::default());
        let mut payload = serde_json::to_value(settings).unwrap();
        payload["display"].as_object_mut().unwrap().remove("usage");
        payload["display"]["dock"]["titleSize"] = 19.into();
        let decoded: PortableSettings = serde_json::from_value(payload).unwrap();
        let restored = decoded.restore(true);
        restored.validate().unwrap();
        assert_eq!(restored.display.usage, crate::model::UsageFontSettings::default());
        assert_eq!(restored.display.dock.title_size, 19);
        assert!(restored.autostart);
    }

    #[test]
    fn import_merges_and_requires_explicit_overwrite_without_clearing_missing_secret() {
        let first = mailbox("a@example.com", None);
        let unrelated = mailbox("existing@example.com", None);
        let mut config = AppConfig {
            accounts: vec![first.account("keep-id".into()), unrelated.account("unrelated-id".into())],
            codex_executable: "this-machine".into(),
            ..AppConfig::default()
        };
        config.settings.autostart = true;
        config.dock.edge = "right".into();
        let previous_balance = crate::model::Snapshot::empty("deepseek");
        config.quota_cache = vec![previous_balance.clone(), crate::model::Snapshot::empty("codex")];
        config.deepseek_history = Some(crate::balance_history::BalanceHistory::record(None, "original-scope", previous_balance));
        let data = BackupData {
            settings: Some((&Settings { theme: "light".into(), ..Settings::default() }).into()),
            deepseek: Some(Zeroizing::new(KEY.into())),
            accounts: vec![first, mailbox("new@example.com", Some(CODE))],
        };
        let read = |key: &str| Ok(matches!(key, "mail:keep-id" | "deepseek").then(|| Zeroizing::new("original".into())));
        let preview = summary(&config, &data, "token", read).unwrap();
        assert!(preview.accounts[0].existing_has_secret);
        assert!(!preview.accounts[0].has_secret);
        assert!(preview.deepseek_conflict);
        assert!(plan_import(&config, &data, &preview, ImportSelection {
            settings: false, deepseek: true, overwrite_deepseek: false, accounts: vec![],
        }, read).is_err());
        let planned = plan_import(&config, &data, &preview, ImportSelection {
            settings: true, deepseek: false, overwrite_deepseek: false,
            accounts: vec![AccountChoice { index: 0, overwrite: true }, AccountChoice { index: 1, overwrite: false }],
        }, read).unwrap();
        assert_eq!(planned.next.settings.theme, "light");
        assert!(planned.next.settings.autostart);
        assert_eq!(planned.next.codex_executable, "this-machine");
        assert_eq!(planned.next.dock.edge, "right");
        assert_eq!(planned.next.accounts.len(), 3);
        assert_eq!(planned.next.accounts[0].id, "keep-id");
        assert_eq!(planned.next.accounts[1].id, "unrelated-id");
        assert_ne!(planned.next.accounts[2].id, "keep-id");
        assert_eq!(planned.changes.len(), 1);
        assert_eq!(planned.changes[0].after.as_str(), CODE);
        assert!(planned.deepseek_configured);
        assert!(planned.next.deepseek_history.is_some());
        let replaced_key = plan_import(&config, &data, &preview, ImportSelection {
            settings: false, deepseek: true, overwrite_deepseek: true, accounts: vec![],
        }, read).unwrap();
        assert!(replaced_key.next.deepseek_history.is_none());
        assert_eq!(replaced_key.next.quota_cache.len(), 1);
        assert_eq!(replaced_key.next.quota_cache[0].provider_id, "codex");
    }

    #[test]
    fn rolls_back_both_overwritten_and_new_credentials_on_persist_failure() {
        let data = RefCell::new(HashMap::from([("deepseek".into(), "previous-key".into())]));
        let changes = [
            SecretChange { key: "deepseek".into(), before: Some(Zeroizing::new("previous-key".into())), after: Zeroizing::new(KEY.into()) },
            SecretChange { key: "mail:new".into(), before: None, after: Zeroizing::new(CODE.into()) },
        ];
        let write = |key: &str, value: Option<&str>| {
            if let Some(value) = value { data.borrow_mut().insert(key.to_string(), value.to_string()); }
            else { data.borrow_mut().remove(key); }
            Ok(())
        };
        let result = write_changes(&changes, write, || Err("config write failed".into()));
        assert_eq!(result.unwrap_err(), "config write failed");
        assert_eq!(*data.borrow(), HashMap::from([("deepseek".into(), "previous-key".into())]));
        let result = write_changes(&changes, |key, value| {
            if key == "mail:new" && value.is_some() { return Err("credential write failed".into()); }
            write(key, value)
        }, || panic!("config must not be committed after a credential error"));
        assert_eq!(result.unwrap_err(), "credential write failed");
        assert_eq!(*data.borrow(), HashMap::from([("deepseek".into(), "previous-key".into())]));
    }

    #[test]
    fn expired_preview_cannot_be_applied() {
        let mut entry = Some(Session { id: "temporary".into(), created: Instant::now() - SESSION_TTL, bytes: vec![], preview: None });
        assert!(get_session(&mut entry, "temporary").is_err());
        assert!(entry.is_none());
    }
}
