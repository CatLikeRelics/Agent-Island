use crate::config::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::Path,
    sync::Mutex,
};
use tauri::{
    ipc::Channel, AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

const PUBLIC_KEY: Option<&str> = option_env!("AGENT_ISLAND_UPDATE_PUBLIC_KEY");
const PROGRESS_WINDOW: &str = "update-progress";

#[derive(Clone, Serialize)]
#[serde(
    tag = "phase",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum UpdatePhase {
    Preparing,
    Downloading {
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    Verifying,
    Installing,
    Failed {
        message: String,
    },
}

#[derive(Clone, Serialize)]
pub(crate) struct UpdateProgress {
    version: String,
    theme: String,
    opacity: u8,
    #[serde(flatten)]
    phase: UpdatePhase,
}

#[derive(Default)]
struct ProgressWindowState {
    current: Option<UpdateProgress>,
    listener: Option<Channel<UpdateProgress>>,
}

#[derive(Default)]
pub(crate) struct UpdateProgressState(Mutex<ProgressWindowState>);

impl UpdateProgressState {
    fn publish(&self, progress: UpdateProgress) {
        if let Ok(mut state) = self.0.lock() {
            if let Some(listener) = &state.listener {
                let _ = listener.send(progress.clone());
            }
            state.current = Some(progress);
        }
    }
}

#[tauri::command]
pub(crate) async fn update_progress_subscribe(
    window: WebviewWindow,
    state: State<'_, UpdateProgressState>,
    on_progress: Channel<UpdateProgress>,
) -> Result<(), String> {
    if window.label() != PROGRESS_WINDOW {
        return Err("此命令仅供更新进度窗口使用".into());
    }
    let mut state = state.0.lock().map_err(|_| "更新进度不可用")?;
    if let Some(progress) = &state.current {
        on_progress
            .send(progress.clone())
            .map_err(|_| "无法读取更新进度")?;
    }
    state.listener = Some(on_progress);
    Ok(())
}

#[cfg(windows)]
async fn show_progress_window(app: &AppHandle) -> Result<(), String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = (|| {
            if let Some(window) = handle.get_webview_window(PROGRESS_WINDOW) {
                window.set_closable(false)?;
                window.unminimize()?;
                window.show()?;
                return window.set_focus();
            }
            WebviewWindowBuilder::new(
                &handle,
                PROGRESS_WINDOW,
                WebviewUrl::App("index.html?view=update-progress".into()),
            )
            .title("Agent Island 更新")
            .inner_size(440.0, 225.0)
            .min_inner_size(360.0, 205.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .maximizable(false)
            .closable(false)
            .center()
            .build()?;
            Ok(())
        })();
        let _ = send.send(result.map_err(|_| "无法打开更新进度窗口".to_string()));
    })
    .map_err(|_| "无法打开更新进度窗口")?;
    receive.await.map_err(|_| "无法打开更新进度窗口")?
}

pub(crate) fn progress_window_is_open(app: &AppHandle) -> bool {
    app.get_webview_window(PROGRESS_WINDOW)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

fn decode_signature_text(encoded: &str) -> Result<String, String> {
    STANDARD
        .decode(encoded.trim())
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or_else(|| "签名编码无效".into())
}

pub(crate) fn public_key() -> Result<PublicKey, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("应用更新仅支持 Windows x64".into());
    }
    let key = PUBLIC_KEY.ok_or("当前构建没有内置更新公钥，请使用已签名的安装版")?;
    PublicKey::decode(&decode_signature_text(key)?).map_err(|_| "内置的更新公钥无效".into())
}

pub(crate) fn installer_name(version: &Version) -> String {
    format!("Agent-Island_{version}_x64-setup.exe")
}

pub(crate) const MAX_SIGNATURE_BYTES: u64 = 64 * 1024;

pub(crate) fn parse_signature(input: impl Read) -> Result<Signature, String> {
    let mut encoded = String::new();
    input
        .take(MAX_SIGNATURE_BYTES + 1)
        .read_to_string(&mut encoded)
        .map_err(|_| "无法读取安装包签名")?;
    if encoded.len() as u64 > MAX_SIGNATURE_BYTES {
        return Err("安装包签名文件过大".into());
    }
    Signature::decode(&decode_signature_text(&encoded)?).map_err(|_| "安装包签名格式无效".into())
}

fn verify_installer(
    key: &PublicKey,
    signature: &Signature,
    version: &Version,
    file: File,
) -> Result<(), String> {
    let signed_version = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"));
    if signed_version != Some(version.to_string().as_str()) {
        return Err(format!("安装包签名中的版本号与更新版本 {version} 不一致"));
    }
    let verify_error = || format!("版本 {version} 的安装包签名校验失败，请重新打包");
    let mut verifier = key.verify_stream(signature).map_err(|_| verify_error())?;
    let mut reader = BufReader::with_capacity(128 * 1024, file);
    loop {
        let bytes = reader.fill_buf().map_err(|_| "无法读取安装包")?;
        if bytes.is_empty() {
            break;
        }
        verifier.update(bytes);
        let consumed = bytes.len();
        reader.consume(consumed);
    }
    verifier.finalize().map_err(|_| verify_error())
}

#[cfg(windows)]
fn prepare_installer(
    version: &Version,
    staging_root: &Path,
    report: &dyn Fn(UpdatePhase),
    stage: impl FnOnce(&Path, &dyn Fn(UpdatePhase)) -> Result<Signature, String>,
) -> Result<(tempfile::TempDir, File), String> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

    let key = public_key()?;
    fs::create_dir_all(staging_root).map_err(|_| "无法创建更新缓存目录")?;
    if let Ok(entries) = fs::read_dir(staging_root) {
        for entry in entries.flatten() {
            let expired = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|modified| modified.elapsed().ok())
                .is_some_and(|age| age.as_secs() >= 86400);
            if expired
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
                && entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("installer-")
            {
                let _ = fs::remove_file(entry.path().join("setup.exe"));
                let _ = fs::remove_dir(entry.path());
            }
        }
    }
    let staging = tempfile::Builder::new()
        .prefix("installer-")
        .tempdir_in(staging_root)
        .map_err(|_| "无法创建更新暂存目录")?;
    let staged_path = staging.path().join("setup.exe");
    let signature = stage(&staged_path, report)?;
    report(UpdatePhase::Verifying);

    // Keep Windows' write/delete sharing disabled from verification through process creation.
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&staged_path)
        .map_err(|_| "无法锁定已暂存的安装包")?;
    verify_installer(
        &key,
        &signature,
        version,
        lock.try_clone().map_err(|_| "无法读取暂存安装包")?,
    )?;
    Ok((staging, lock))
}

#[cfg(windows)]
pub(crate) async fn install_update(
    app: AppHandle,
    state: &AppState,
    version: Version,
    stage: impl FnOnce(&Path, &dyn Fn(UpdatePhase)) -> Result<Signature, String> + Send + 'static,
) -> Result<(), String> {
    let mut started = state
        .update_install
        .try_lock()
        .map_err(|_| "正在准备安装更新")?;
    if *started {
        return Err("更新安装程序已经启动".into());
    }
    if !version.cmp_precedence(&app.package_info().version).is_gt() {
        return Err("请选择比当前版本更新的安装包".into());
    }
    let staging_root = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "无法定位本地应用数据目录")?
        .join("local-updates");
    let report = {
        let (theme, opacity) = {
            let config = state.config.lock().map_err(|_| "配置不可用")?;
            (config.settings.theme.clone(), config.settings.opacity)
        };
        let app = app.clone();
        let version = version.to_string();
        move |phase| {
            app.state::<UpdateProgressState>().publish(UpdateProgress {
                version: version.clone(),
                theme: theme.clone(),
                opacity,
                phase,
            });
        }
    };
    report(UpdatePhase::Preparing);

    let result: Result<(), String> = async {
        show_progress_window(&app).await?;
        let worker_report = report.clone();
        let (staging, locked_installer) = tauri::async_runtime::spawn_blocking(move || {
            prepare_installer(&version, &staging_root, &worker_report, stage)
        })
        .await
        .map_err(|_| "无法准备更新安装包")??;
        report(UpdatePhase::Installing);
        let _plug_idle = crate::mijia_power::POWER_READ.lock().await;
        state.peripherals.stop();
        std::process::Command::new(staging.path().join("setup.exe"))
            .args(["/P", "/UPDATE", "/R"])
            .current_dir(staging.path())
            .spawn()
            .map_err(|error| format!("无法启动更新安装程序：{error}"))?;
        drop(locked_installer);
        let _ = staging.keep();
        *started = true;
        app.exit(0);
        Ok(())
    }
    .await;
    if let Err(error) = &result {
        report(UpdatePhase::Failed {
            message: error.clone(),
        });
        if let Some(window) = app.get_webview_window(PROGRESS_WINDOW) {
            let _ = window.set_closable(true);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    // Public test material for `Agent Island signing fixture`, generated with Tauri's signer.
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDYxQzI1NUExMENGMDUyQjQKUldTMFV2QU1vVlhDWVV1QXRoU1ZZZHl6ekdRK2hka0ZBdTJXaDZ5VmpDbkFzSFQvV2YrK3RrQlIK";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTMFV2QU1vVlhDWVR5VWhNTXlpL21DOThKb2dQcVMyMXFJT0wzZ2xtMWVlNGprNlpDWUtYU1d6ZTVQbW42eHJjRVlMT0xXaWY0SjZNanJYNThYRFdYdHYrRC82UlNlM2d3PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NDQzOTkzCWZpbGU6Zml4dHVyZS5iaW4JdmVyc2lvbjowLjQuMTYKOUJGNjBHeHQ1ZFRST3RjM0xBUlVYV3NyUUV6dmhnZCtKNTZNa1pENzNMN0duanh4bDVuOENQc2xxTXFic0Q2NTRSU09SRUlmZyt6ZHVVQlRQWFpvQ0E9PQo=";

    #[test]
    fn rejects_changed_installer_bytes_and_mismatched_versions() {
        let release = tempfile::tempdir().unwrap();
        let version = Version::parse("0.4.16").unwrap();
        let installer = release.path().join(installer_name(&version));
        let key = PublicKey::decode(&decode_signature_text(KEY).unwrap()).unwrap();
        fs::write(&installer, b"Agent Island signing fixture").unwrap();
        assert!(parse_signature(&b""[..]).is_err());
        let signature = parse_signature(SIGNATURE.as_bytes()).unwrap();
        let verify =
            |version| verify_installer(&key, &signature, version, File::open(&installer).unwrap());
        assert!(verify(&version).is_ok());
        let different_version = Version::parse("0.4.17").unwrap();
        assert!(verify(&different_version).is_err());
        fs::write(&installer, b"changed installer").unwrap();
        assert!(verify(&version).is_err());
    }
}
