use crate::config::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager, State, WebviewWindow};

const PUBLIC_KEY: Option<&str> = option_env!("AGENT_ISLAND_UPDATE_PUBLIC_KEY");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    current_version: String,
    directory: Option<String>,
    enabled: bool,
}

fn directory(state: &AppState) -> Result<Option<PathBuf>, String> {
    Ok(state
        .config
        .lock()
        .map_err(|_| "配置不可用")?
        .local_update_directory
        .clone())
}

#[tauri::command]
pub fn local_update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateSettings, String> {
    Ok(UpdateSettings {
        current_version: app.package_info().version.to_string(),
        directory: directory(&state)?.map(|path| path.to_string_lossy().into_owned()),
        enabled: cfg!(all(windows, target_arch = "x86_64")) && PUBLIC_KEY.is_some(),
    })
}

#[tauri::command]
pub async fn local_update_choose_directory(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let _operation = state
            .local_update_install
            .try_lock()
            .map_err(|_| "正在准备安装更新")?;
        let starting_dir = directory(&state)?;
        let selection = tauri::async_runtime::spawn_blocking(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_parent(&window)
                .set_title("选择本地 release 目录");
            if let Some(path) = starting_dir.filter(|path| path.is_dir()) {
                dialog = dialog.set_directory(path);
            }
            dialog.pick_folder()
        })
        .await
        .map_err(|_| "无法打开目录选择窗口")?;
        let Some(path) = selection else {
            return Ok(None);
        };
        fs::read_dir(&path).map_err(|_| "无法读取所选目录")?;
        let mut config = state.config.lock().map_err(|_| "配置不可用")?;
        let mut updated = config.clone();
        updated.local_update_directory = Some(path.clone());
        state.save(&updated)?;
        *config = updated;
        Ok(Some(path.to_string_lossy().into_owned()))
    }
    #[cfg(not(windows))]
    {
        let _ = (window, state);
        Err("本地更新仅支持 Windows 桌面版".into())
    }
}

fn selected_directory(state: &AppState) -> Result<PathBuf, String> {
    directory(state)?.ok_or_else(|| "请先选择本地 release 目录".into())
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
        return Err("本地更新仅支持 Windows x64".into());
    }
    let key = PUBLIC_KEY.ok_or("当前构建没有内置本地更新公钥，请使用已签名的安装版")?;
    PublicKey::decode(&decode_signature_text(key)?).map_err(|_| "内置的本地更新公钥无效".into())
}

struct Candidate {
    version: Version,
    installer: PathBuf,
}

pub(crate) fn installer_name(version: &Version) -> String {
    format!("Agent-Island_{version}_x64-setup.exe")
}

fn candidate(path: &Path, version: Version) -> Option<Candidate> {
    if !fs::symlink_metadata(path).ok()?.is_dir() {
        return None;
    }
    let installer = path.join(installer_name(&version));
    fs::symlink_metadata(&installer)
        .ok()?
        .is_file()
        .then_some(Candidate { version, installer })
}

fn newest_candidate(directory: &Path, current: &Version) -> Result<Option<Candidate>, String> {
    let entries =
        fs::read_dir(directory).map_err(|_| "无法读取本地 release 目录，请确认目录仍然可用")?;
    Ok(entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let version = Version::parse(entry.file_name().to_str()?).ok()?;
            if !version.cmp_precedence(current).is_gt() {
                return None;
            }
            candidate(&entry.path(), version)
        })
        .max_by(|left, right| left.version.cmp(&right.version)))
}

fn read_signature(candidate: &Candidate) -> Result<Signature, String> {
    let file = File::open(candidate.installer.with_extension("exe.sig"))
        .map_err(|_| format!("版本 {} 的安装包缺少可读取的签名文件", candidate.version))?;
    parse_signature(file)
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

#[tauri::command]
pub async fn local_update_check(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let current = app.package_info().version.clone();
    let directory = selected_directory(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let key = public_key()?;
        let Some(candidate) = newest_candidate(&directory, &current)? else {
            return Ok(None);
        };
        let signature = read_signature(&candidate)?;
        let installer = File::open(&candidate.installer).map_err(|_| "无法读取安装包")?;
        verify_installer(&key, &signature, &candidate.version, installer)?;
        Ok(Some(candidate.version.to_string()))
    })
    .await
    .map_err(|_| "无法完成本地更新检查")?
}

#[cfg(windows)]
fn prepare_installer(
    version: &Version,
    staging_root: &Path,
    stage: impl FnOnce(&Version, &Path) -> Result<Signature, String>,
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
    let signature = stage(version, &staged_path)?;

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

#[tauri::command]
pub async fn local_update_install(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let directory = selected_directory(&state)?;
        install_update(app, &state, &version, move |version, staged_path| {
            let candidate = candidate(&directory.join(version.to_string()), version.clone())
                .ok_or("找不到该版本的安装包，请重新检查")?;
            let signature = read_signature(&candidate)?;
            let mut source = File::open(&candidate.installer).map_err(|_| "无法读取安装包")?;
            let mut target = File::create_new(staged_path).map_err(|_| "无法暂存安装包")?;
            std::io::copy(&mut source, &mut target)
                .map_err(|_| "无法复制安装包，请检查磁盘空间")?;
            Ok(signature)
        })
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, state, version);
        Err("本地更新仅支持 Windows 桌面版".into())
    }
}

#[cfg(windows)]
pub(crate) async fn install_update(
    app: AppHandle,
    state: &AppState,
    version: &str,
    stage: impl FnOnce(&Version, &Path) -> Result<Signature, String> + Send + 'static,
) -> Result<(), String> {
    let mut started = state
        .local_update_install
        .try_lock()
        .map_err(|_| "正在准备安装更新")?;
    if *started {
        return Err("更新安装程序已经启动".into());
    }
    let version = Version::parse(version).map_err(|_| "无效的更新版本号")?;
    if !version.cmp_precedence(&app.package_info().version).is_gt() {
        return Err("请选择比当前版本更新的安装包".into());
    }
    let staging_root = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "无法定位本地应用数据目录")?
        .join("local-updates");
    let (staging, locked_installer) = tauri::async_runtime::spawn_blocking(move || {
        prepare_installer(&version, &staging_root, stage)
    })
    .await
    .map_err(|_| "无法准备更新安装包")??;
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

#[cfg(test)]
mod tests {
    use super::*;

    // Public test material for `Agent Island signing fixture`, generated with Tauri's signer.
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDYxQzI1NUExMENGMDUyQjQKUldTMFV2QU1vVlhDWVV1QXRoU1ZZZHl6ekdRK2hka0ZBdTJXaDZ5VmpDbkFzSFQvV2YrK3RrQlIK";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTMFV2QU1vVlhDWVR5VWhNTXlpL21DOThKb2dQcVMyMXFJT0wzZ2xtMWVlNGprNlpDWUtYU1d6ZTVQbW42eHJjRVlMT0xXaWY0SjZNanJYNThYRFdYdHYrRC82UlNlM2d3PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NDQzOTkzCWZpbGU6Zml4dHVyZS5iaW4JdmVyc2lvbjowLjQuMTYKOUJGNjBHeHQ1ZFRST3RjM0xBUlVYV3NyUUV6dmhnZCtKNTZNa1pENzNMN0duanh4bDVuOENQc2xxTXFic0Q2NTRSU09SRUlmZyt6ZHVVQlRQWFpvQ0E9PQo=";

    #[test]
    fn finds_the_newest_installer_by_semver() {
        let release = tempfile::tempdir().unwrap();
        for version in ["0.4.9", "0.4.10", "0.4.12"] {
            let path = release.path().join(version);
            fs::create_dir(&path).unwrap();
            if version != "0.4.12" {
                File::create(path.join(installer_name(&Version::parse(version).unwrap()))).unwrap();
            }
        }
        fs::create_dir(release.path().join("csharp-helper")).unwrap();
        let latest = newest_candidate(release.path(), &Version::parse("0.4.8").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(latest.version, Version::parse("0.4.10").unwrap());
        assert!(newest_candidate(release.path(), &latest.version)
            .unwrap()
            .is_none());
    }

    #[test]
    fn rejects_changed_installer_bytes_and_mismatched_versions() {
        let release = tempfile::tempdir().unwrap();
        let version = Version::parse("0.4.16").unwrap();
        let candidate = Candidate {
            installer: release.path().join(installer_name(&version)),
            version,
        };
        let key = PublicKey::decode(&decode_signature_text(KEY).unwrap()).unwrap();
        fs::write(&candidate.installer, b"Agent Island signing fixture").unwrap();
        assert!(read_signature(&candidate).is_err());
        fs::write(candidate.installer.with_extension("exe.sig"), SIGNATURE).unwrap();
        let signature = read_signature(&candidate).unwrap();
        let verify = |version| {
            verify_installer(
                &key,
                &signature,
                version,
                File::open(&candidate.installer).unwrap(),
            )
        };
        assert!(verify(&candidate.version).is_ok());
        let different_version = Version::parse("0.4.17").unwrap();
        assert!(verify(&different_version).is_err());
        fs::write(&candidate.installer, b"changed installer").unwrap();
        assert!(verify(&candidate.version).is_err());
    }
}
