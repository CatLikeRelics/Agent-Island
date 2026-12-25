use crate::{
    config::AppState,
    update_installer::{self, UpdatePhase},
};
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    header,
    redirect::Policy,
    StatusCode, Url,
};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, Read, Write},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State};

const REPOSITORY: &str = "CatLikeRelics/Agent-Island";
const API: &str = "https://api.github.com/repos/CatLikeRelics/Agent-Island/releases";
const MAX_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubSettings {
    current_version: String,
    enabled: bool,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Clone, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    state: String,
}

struct Package {
    version: Version,
    tag_name: String,
    installer: Asset,
    signature: Asset,
}

impl Release {
    fn newer_package(self, current: &Version) -> Result<Option<Package>, String> {
        if self.draft || self.prerelease {
            return Ok(None);
        }
        let tag = self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name);
        let version = Version::parse(tag).map_err(|_| "GitHub Release 的标签不是有效版本号")?;
        if !version.pre.is_empty() || !version.cmp_precedence(current).is_gt() {
            return Ok(None);
        }
        let name = update_installer::installer_name(&version);
        let find = |name: &str, max_size: u64| {
            self.assets
                .iter()
                .find(|asset| {
                    asset.name == name
                        && asset.state == "uploaded"
                        && (1..=max_size).contains(&asset.size)
                })
                .cloned()
                .ok_or_else(|| format!("GitHub Release v{version} 缺少可用附件 {name}"))
        };
        let installer = find(&name, MAX_INSTALLER_BYTES)?;
        let signature = find(
            &format!("{name}.sig"),
            update_installer::MAX_SIGNATURE_BYTES,
        )?;
        Ok(Some(Package {
            version,
            tag_name: self.tag_name,
            installer,
            signature,
        }))
    }
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent("Agent-Island-Updater")
        .https_only(true)
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "无法初始化 GitHub 更新连接".into())
}

fn request(client: &Client, url: &str) -> RequestBuilder {
    client
        .get(url)
        .header(header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
}

fn check_status(response: Response) -> Result<Response, String> {
    match response.status() {
        status if status.is_success() => Ok(response),
        StatusCode::NOT_FOUND => Err("无法找到公开的 GitHub Release，请稍后再试".into()),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            Err("GitHub 拒绝访问或限制了请求，请稍后再试".into())
        }
        status => Err(format!("GitHub 请求失败（HTTP {}）", status.as_u16())),
    }
}

fn latest_package(client: &Client, current: &Version) -> Result<Option<Package>, String> {
    let response = request(client, &format!("{API}/latest"))
        .send()
        .map_err(|_| "无法连接 GitHub，请检查网络")?;
    if response.status() == StatusCode::NOT_FOUND {
        // A public repository with no stable release also returns 404 from /latest.
        let list = request(client, API)
            .query(&[("per_page", 1)])
            .send()
            .map_err(|_| "无法连接 GitHub，请检查网络")?;
        check_status(list)?;
        return Ok(None);
    }
    let release: Release = serde_json::from_reader(check_status(response)?.take(4 * 1024 * 1024))
        .map_err(|_| "GitHub Release 数据无效")?;
    release.newer_package(current)
}

fn asset_redirect(location: &str) -> Result<Url, String> {
    let url = Url::parse(location).map_err(|_| "GitHub 附件下载地址无效")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || !url
            .host_str()
            .is_some_and(|host| host.ends_with(".githubusercontent.com"))
    {
        return Err("GitHub 附件重定向到了不受支持的地址".into());
    }
    Ok(url)
}

fn download_asset(
    client: &Client,
    tag: &str,
    asset: &Asset,
    target: impl Write,
    on_progress: impl FnMut(u64),
) -> Result<(), String> {
    let timeout = Duration::from_secs(300);
    let network_error = || format!("无法下载 GitHub 附件 {}", asset.name);
    let mut url = Url::parse(&format!(
        "https://github.com/{REPOSITORY}/releases/download"
    ))
    .map_err(|_| "GitHub Release 下载地址无效")?;
    url.path_segments_mut()
        .map_err(|_| "GitHub Release 下载地址无效")?
        .push(tag)
        .push(&asset.name);
    let mut response = client
        .get(url)
        .timeout(timeout)
        .send()
        .map_err(|_| network_error())?;
    if response.status() == StatusCode::FOUND {
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or("GitHub 附件缺少下载地址")?;
        response = client
            .get(asset_redirect(location)?)
            .timeout(timeout)
            .send()
            .map_err(|_| network_error())?;
    }
    let copied = copy_asset_body(check_status(response)?, target, asset.size, on_progress)
        .map_err(|_| format!("下载或保存 GitHub 附件 {} 失败", asset.name))?;
    if copied != asset.size {
        return Err(format!("GitHub 附件 {} 的下载大小不匹配", asset.name));
    }
    Ok(())
}

fn copy_asset_body(
    source: impl Read,
    mut target: impl Write,
    total: u64,
    mut on_progress: impl FnMut(u64),
) -> io::Result<u64> {
    let mut source = source.take(total + 1);
    let mut buffer = [0; 64 * 1024];
    let mut downloaded = 0;
    let mut next_report = Instant::now();
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        target.write_all(&buffer[..read])?;
        downloaded += read as u64;
        let now = Instant::now();
        if downloaded < total && now >= next_report {
            on_progress(downloaded);
            next_report = now + Duration::from_millis(100);
        }
    }
    if downloaded == total {
        on_progress(downloaded);
    }
    Ok(downloaded)
}

#[tauri::command]
pub fn github_update_settings(app: AppHandle) -> GitHubSettings {
    GitHubSettings {
        current_version: app.package_info().version.to_string(),
        enabled: update_installer::public_key().is_ok(),
    }
}

#[tauri::command]
pub async fn github_update_check(app: AppHandle) -> Result<Option<String>, String> {
    Ok(check_for_update(&app)
        .await?
        .map(|package| package.version.to_string()))
}

async fn check_for_update(app: &AppHandle) -> Result<Option<Package>, String> {
    let current = app.package_info().version.clone();
    tauri::async_runtime::spawn_blocking(move || {
        update_installer::public_key()?;
        latest_package(&client()?, &current)
    })
    .await
    .map_err(|_| "无法完成 GitHub 更新检查")?
}

#[tauri::command]
pub async fn github_update_install(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let version = Version::parse(&version).map_err(|_| "无效的更新版本号")?;
        let package = check_for_update(&app)
            .await?
            .filter(|package| package.version == version)
            .ok_or("GitHub Release 已变化，请重新检查更新")?;
        install_package(app, &state, package).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, state, version);
        Err("GitHub 更新仅支持 Windows 桌面版".into())
    }
}

#[cfg(windows)]
async fn install_package(app: AppHandle, state: &AppState, package: Package) -> Result<(), String> {
    update_installer::install_update(app, state, package.version, move |staged_path, report| {
        let client = client()?;
        let mut signature_bytes = Vec::new();
        download_asset(
            &client,
            &package.tag_name,
            &package.signature,
            &mut signature_bytes,
            |_| {},
        )?;
        let signature = update_installer::parse_signature(signature_bytes.as_slice())?;
        let installer = File::create_new(staged_path).map_err(|_| "无法暂存 GitHub 安装包")?;
        let total_bytes = package.installer.size;
        let on_progress = |downloaded_bytes| {
            report(UpdatePhase::Downloading {
                downloaded_bytes,
                total_bytes,
            })
        };
        on_progress(0);
        download_asset(
            &client,
            &package.tag_name,
            &package.installer,
            installer,
            on_progress,
        )?;
        Ok(signature)
    })
    .await
}

#[cfg(windows)]
pub(crate) fn check_on_startup(app: AppHandle) {
    use rfd::{AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};

    tauri::async_runtime::spawn(async move {
        let Ok(Some(package)) = check_for_update(&app).await else {
            return;
        };
        let state = app.state::<AppState>();
        if !state
            .update_install
            .try_lock()
            .is_ok_and(|started| !*started)
        {
            return;
        }

        const UPDATE: &str = "立即更新";
        let mut dialog = AsyncMessageDialog::new()
            .set_title("Agent Island 更新")
            .set_description(format!(
                "发现新版本 v{}。是否立即下载并更新？\n\n安装时 Agent Island 会自动重启。",
                package.version
            ))
            .set_buttons(MessageButtons::OkCancelCustom("稍后".into(), UPDATE.into()));
        if let Some(window) = app
            .get_webview_window("main")
            .filter(|window| window.is_visible().unwrap_or(false))
        {
            dialog = dialog.set_parent(&window);
        }
        if dialog.show().await != MessageDialogResult::Custom(UPDATE.into()) {
            return;
        }

        if let Err(error) = install_package(app.clone(), &state, package).await {
            if update_installer::progress_window_is_open(&app) {
                return;
            }
            let _ = AsyncMessageDialog::new()
                .set_title("Agent Island 更新失败")
                .set_description(error)
                .set_level(MessageLevel::Error)
                .show()
                .await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, stable: bool, signed: bool) -> Release {
        let mut assets = vec![Asset {
            name: "Agent-Island_0.4.20_x64-setup.exe".into(),
            size: 1234,
            state: "uploaded".into(),
        }];
        if signed {
            assets.push(Asset {
                name: "Agent-Island_0.4.20_x64-setup.exe.sig".into(),
                size: 444,
                state: "uploaded".into(),
            });
        }
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: !stable,
            assets,
        }
    }

    #[test]
    fn selects_the_signed_windows_package_from_a_newer_stable_release() {
        let current = Version::parse("0.4.9").unwrap();
        let package = release("v0.4.20", true, true)
            .newer_package(&current)
            .unwrap()
            .unwrap();
        assert_eq!(package.version, Version::parse("0.4.20").unwrap());
        assert_eq!(package.tag_name, "v0.4.20");
        assert_eq!(
            package.signature.name,
            format!("{}.sig", package.installer.name)
        );
        assert!(release("v0.4.20", true, false)
            .newer_package(&current)
            .is_err());
        assert!(release("v0.4.20", false, true)
            .newer_package(&current)
            .unwrap()
            .is_none());
        assert!(release("v0.4.20", true, true)
            .newer_package(&package.version)
            .unwrap()
            .is_none());
    }

    #[test]
    fn restricts_asset_redirects_to_https_github_content_hosts() {
        assert!(asset_redirect("https://release-assets.githubusercontent.com/package").is_ok());
        assert!(asset_redirect("http://release-assets.githubusercontent.com/package").is_err());
        assert!(asset_redirect("https://githubusercontent.com.example.org/package").is_err());
    }

    #[test]
    fn reports_written_bytes_and_finishes_at_the_exact_asset_size() {
        let source = vec![42; 150 * 1024];
        let mut output = Vec::new();
        let total = source.len() as u64;
        let mut progress = Vec::new();
        assert_eq!(
            copy_asset_body(source.as_slice(), &mut output, total, |bytes| progress
                .push(bytes))
            .unwrap(),
            total
        );
        assert_eq!(output, source);
        assert_eq!(progress.first(), Some(&(64 * 1024)));
        assert_eq!(progress.last(), Some(&total));
        assert!(progress.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn truncated_or_oversized_downloads_do_not_report_completion() {
        let total = 12;
        for source in [&b"short"[..], &b"too many bytes"[..]] {
            let mut progress = Vec::new();
            let copied =
                copy_asset_body(source, io::sink(), total, |bytes| progress.push(bytes)).unwrap();
            assert_ne!(copied, total);
            assert!(progress.iter().all(|&bytes| bytes < total));
        }
    }
}
