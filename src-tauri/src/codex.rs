use crate::{model::{AppConfig, Snapshot}, quota};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Source { Manual, Desktop, Store, Runtime, Cli }

#[derive(Clone)]
struct Candidate { path: PathBuf, source: Source, version: Option<String> }

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub path: Option<PathBuf>,
    source: Option<Source>,
    version: Option<String>,
    status: &'static str,
    stage: Option<&'static str>,
    message: Option<String>,
    warning: Option<String>,
}

struct Cached {
    configuration: (String, String),
    checked: Instant,
    candidates: Vec<Candidate>,
}

#[derive(Default)]
pub struct Locator {
    cache: Mutex<Option<Cached>>,
    report: Mutex<Option<Report>>,
}

impl Locator {
    pub fn report(&self) -> Option<Report> {
        self.report.lock().ok()?.clone()
    }

    fn candidates(&self, config: &AppConfig, force: bool) -> (Vec<Candidate>, bool) {
        let mut cache = self.cache.lock().unwrap_or_else(|error| error.into_inner());
        let configuration = (config.codex_executable.clone(), config.codex_home.clone());
        if let Some(entry) = cache.as_ref() {
            if !force && entry.configuration == configuration
                && entry.checked.elapsed() < Duration::from_secs(60)
                && entry.candidates.iter().all(|item| item.path.is_file())
            {
                return (entry.candidates.clone(), true);
            }
        }
        let candidates = discover(config);
        *cache = Some(Cached { configuration, checked: Instant::now(), candidates: candidates.clone() });
        (candidates, false)
    }

    pub fn query(&self, config: &AppConfig, force: bool) -> (Report, Result<Snapshot, String>) {
        let (candidates, cached) = self.candidates(config, force);
        let mut attempted = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(18);
        let mut result = try_candidates(config, candidates, &mut attempted, deadline);
        if cached && (attempted.len() > 1 || result.0.stage.is_some_and(|stage| matches!(stage, "discovery" | "launch" | "protocol"))) {
            let (candidates, _) = self.candidates(config, true);
            if result.1.is_err() && result.0.stage != Some("login") && result.0.stage != Some("quota") {
                let fresh = try_candidates(config, candidates, &mut attempted, deadline);
                if fresh.0.stage != Some("discovery") { result = fresh; }
            }
        }
        if !config.codex_executable.trim().is_empty() && result.0.source != Some(Source::Manual) {
            result.0.warning = Some("手动路径不可用，已尝试自动检测。".into());
        }
        if let Ok(mut latest) = self.report.lock() { *latest = Some(result.0.clone()); }
        result
    }
}

fn manual_path(value: &str) -> Option<PathBuf> {
    let path = PathBuf::from(value.trim());
    (path.is_absolute() && path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("codex.exe")) && path.is_file()).then_some(path)
}

pub fn valid_manual_path(value: &str) -> bool { manual_path(value).is_some() }

fn add(out: &mut Vec<Candidate>, path: PathBuf, source: Source, version: Option<String>) {
    if path.is_absolute() && path.is_file() && !out.iter().any(|item| same_path(&item.path, &path)) {
        out.push(Candidate { path, source, version });
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

fn release_key(value: &str) -> Vec<u32> {
    value.trim_start_matches('v').split('-').next().unwrap_or_default()
        .split('.').map_while(|part| part.parse().ok()).collect()
}

fn discover(config: &AppConfig) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    if let Some(path) = manual_path(&config.codex_executable) {
        add(&mut candidates, path, Source::Manual, None);
    }
    let mut desktop = Vec::new();
    #[cfg(windows)]
    windows_installations::packages(&mut desktop);
    // Limit discovery to the official package layout under the current profile.
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for kind in ["app-server-daemon", "standalone"] {
            let root = home.join(".codex").join("packages").join(kind).join("releases");
            let mut releases: Vec<_> = fs::read_dir(root).into_iter().flatten().flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().into_string().ok()?;
                    let version = release_key(&name);
                    (!version.is_empty() && name.ends_with("-pc-windows-msvc")).then_some((version, entry.path()))
                }).collect();
            releases.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, root) in releases.into_iter().take(2) {
                add(&mut desktop, root.join("bin/codex.exe"), Source::Runtime, None);
            }
        }
    }
    #[cfg(windows)]
    {
        let running = windows_installations::running_paths();
        for item in &desktop {
            if running.iter().any(|path| same_path(path, &item.path)) {
                add(&mut candidates, item.path.clone(), Source::Desktop, item.version.clone());
            }
        }
    }
    for item in desktop { add(&mut candidates, item.path, item.source, item.version); }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        add(&mut candidates, PathBuf::from(local).join("Programs/OpenAI/Codex/bin/codex.exe"), Source::Cli, None);
    }
    let mut bins: Vec<PathBuf> = std::env::var_os("PATH").into_iter().flat_map(|path| {
        std::env::split_paths(&path).collect::<Vec<_>>()
    }).collect();
    #[cfg(windows)]
    bins.extend(windows_installations::user_path());
    if let Some(appdata) = std::env::var_os("APPDATA") { bins.push(PathBuf::from(appdata).join("npm")); }
    for dir in bins.into_iter().filter(|dir| dir.is_absolute()) {
        add(&mut candidates, dir.join("codex.exe"), Source::Cli, None);
        let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" };
        let package_arch = if arch == "aarch64" { "arm64" } else { "x64" };
        let triple = format!("{arch}-pc-windows-msvc");
        let npm = dir.join("node_modules/@openai");
        for package in [npm.join("codex"), npm.join("codex").join(format!("node_modules/@openai/codex-win32-{package_arch}")), npm.join(format!("codex-win32-{package_arch}"))] {
            let vendor = package.join("vendor").join(&triple);
            add(&mut candidates, vendor.join("codex/codex.exe"), Source::Cli, None);
            add(&mut candidates, vendor.join("bin/codex.exe"), Source::Cli, None);
        }
    }
    candidates
}

#[cfg(windows)]
mod windows_installations {
    use super::{add, Candidate, Source};
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    use windows::{core::HSTRING, Management::Deployment::PackageManager, Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED}};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE, RPC_E_CHANGED_MODE},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ},
            Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };

    fn is_openai(family: &str, name: &str) -> bool {
        matches!(family, "OpenAI.Codex_2p2nqsd0c76g0" | "OpenAI.ChatGPT-Desktop_2p2nqsd0c76g0" | "OpenAI.ChatGPT_2p2nqsd0c76g0")
            || (name.starts_with("OpenAI.CodexPrimaryRuntime.") && family.ends_with("_3k8sg7r9htsxt"))
    }

    pub(super) fn packages(out: &mut Vec<Candidate>) {
        struct Apartment(bool);
        impl Drop for Apartment {
            fn drop(&mut self) { if self.0 { unsafe { RoUninitialize() } } }
        }
        let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        if initialized.as_ref().is_err_and(|error| error.code().0 != RPC_E_CHANGED_MODE) { return; }
        let _apartment = Apartment(initialized.is_ok());
        let Ok(manager) = PackageManager::new() else { return };
        let Ok(packages) = manager.FindPackagesByUserSecurityId(&HSTRING::new()) else { return };
        let mut results = Vec::new();
        for package in packages {
            let Ok(id) = package.Id() else { continue };
            let (Ok(family), Ok(name), Ok(root), Ok(version)) = (id.FamilyName(), id.Name(), package.InstalledPath(), id.Version()) else { continue };
            let name = name.to_string_lossy();
            if !is_openai(&family.to_string_lossy(), &name) { continue; }
            let runtime = name.starts_with("OpenAI.CodexPrimaryRuntime.");
            let version = [version.Major, version.Minor, version.Build, version.Revision];
            results.push((runtime, version, PathBuf::from(root.to_os_string())));
        }
        results.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
        for (runtime, [a, b, c, d], root) in results {
            let source = if runtime { Source::Runtime } else { Source::Store };
            for relative in ["app/resources/codex.exe", "resources/codex.exe", "bin/codex.exe", "codex.exe"] {
                add(out, root.join(relative), source.clone(), Some(format!("{a}.{b}.{c}.{d}")));
            }
        }
    }

    pub(super) fn running_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE { return paths; }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut next = Process32FirstW(snapshot, &mut entry);
            while next != 0 {
                let end = entry.szExeFile.iter().position(|&ch| ch == 0).unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case("codex.exe") {
                    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                    if !process.is_null() {
                        let mut buffer = vec![0; 32768];
                        let mut size = buffer.len() as u32;
                        if QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) != 0 {
                            paths.push(PathBuf::from(OsString::from_wide(&buffer[..size as usize])));
                        }
                        CloseHandle(process);
                    }
                }
                next = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        paths
    }

    pub(super) fn user_path() -> Vec<PathBuf> {
        let key: Vec<u16> = "Environment\0".encode_utf16().collect();
        let value: Vec<u16> = "Path\0".encode_utf16().collect();
        let mut data = vec![0u16; 32768];
        let mut size = (data.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size)
        };
        if status != 0 { return vec![]; }
        let count = (size as usize / 2).saturating_sub(1);
        std::env::split_paths(&OsString::from_wide(&data[..count])).collect()
    }
}

fn try_candidates(config: &AppConfig, candidates: Vec<Candidate>, attempted: &mut Vec<PathBuf>, deadline: Instant) -> (Report, Result<Snapshot, String>) {
    let mut report = Report {
        status: "error", stage: Some("discovery"),
        message: Some("没有找到可用的 Codex 组件，请检查 ChatGPT 桌面版或 Codex CLI 是否已安装。".into()),
        ..Report::default()
    };
    for item in candidates {
        if attempted.iter().any(|path| same_path(path, &item.path)) || Instant::now() >= deadline { continue; }
        attempted.push(item.path.clone());
        let mut next = Report { path: Some(item.path.clone()), source: Some(item.source), version: item.version, status: "error", ..Report::default() };
        match query_one(&item.path, config, deadline, &mut next) {
            Ok(snapshot) => { next.status = "ready"; return (next, Ok(snapshot)); }
            Err((stage, message)) => {
                next.stage = Some(stage);
                next.message = Some(message);
                if !matches!(stage, "launch" | "protocol") { report = next; break; }
                report = next;
            }
        }
    }
    let error = report.message.clone().unwrap_or_default();
    (report, Err(error))
}

type QueryError = (&'static str, String);

fn component_version(agent: &str) -> Option<&str> {
    // Desktop sends a product name with spaces, e.g. "Codex Desktop/0.169.0 (...)".
    let (_, version) = agent.split(" (").next()?.rsplit_once('/')?;
    let version = version.split_ascii_whitespace().next()?;
    (version.len() <= 48
        && version.starts_with(|ch: char| ch.is_ascii_digit())
        && version.chars().all(|ch| ch.is_ascii_alphanumeric() || ".+-_".contains(ch)))
        .then_some(version)
}

fn query_one(path: &Path, config: &AppConfig, deadline: Instant, report: &mut Report) -> Result<Snapshot, QueryError> {
    let protocol = || ("protocol", "Codex App Server 启动后未完成握手，或协议不兼容。".into());
    let mut command = Command::new(path);
    command.arg("app-server").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(home) = quota::codex_home(&config.codex_home) { command.env("CODEX_HOME", home); }
    // Use the local login, including when the launching shell has unrelated API credentials.
    for key in ["CODEX_API_KEY", "CODEX_ACCESS_TOKEN", "OPENAI_API_KEY"] { command.env_remove(key); }
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
    let mut child = command.spawn().map_err(|error| ("launch", format!("无法启动 Codex 组件（{}）。", error.raw_os_error().unwrap_or(0))))?;
    let result = (|| {
        let mut input = child.stdin.take().ok_or_else(protocol)?;
        let mut output = BufReader::new(child.stdout.take().ok_or_else(protocol)?);
        let (sender, receiver) = mpsc::sync_channel(16);
        std::thread::spawn(move || loop {
            let mut line = String::new();
            match output.by_ref().take(1024 * 1024).read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if !line.ends_with('\n') => break,
                Ok(_) => {
                    if let Ok(message) = serde_json::from_str::<Value>(&line) {
                        if sender.send(message).is_err() { break; }
                    }
                }
            }
        });
        let response = |id, expires: Instant| -> Option<Value> {
            loop {
                let message = receiver.recv_timeout(expires.checked_duration_since(Instant::now())?).ok()?;
                if message["id"] == id { return Some(message); }
            }
        };
        let handshake = deadline.min(Instant::now() + Duration::from_secs(4));
        writeln!(input, "{}", json!({"method":"initialize","id":0,"params":{"clientInfo":{"name":"agent_island","title":"Agent Island","version":env!("CARGO_PKG_VERSION")}}})).map_err(|_| protocol())?;
        let initialized = response(0, handshake).and_then(|message| message.get("result").cloned()).ok_or_else(protocol)?;
        if let Some(version) = initialized["userAgent"].as_str().and_then(component_version) {
            report.version = Some(version.into());
        }
        writeln!(input, "{}", json!({"method":"initialized"})).map_err(|_| protocol())?;
        writeln!(input, "{}", json!({"method":"account/read","id":1,"params":{"refreshToken":false}})).map_err(|_| protocol())?;
        let account = response(1, deadline.min(Instant::now() + Duration::from_secs(4)))
            .and_then(|message| message.get("result").cloned()).ok_or_else(protocol)?;
        let login = || ("login", "请在本机 ChatGPT 或 Codex 中登录 ChatGPT 账号，再重新检测。".into());
        let account_type = account["account"]["type"].as_str().ok_or_else(login)?;
        if account_type != "chatgpt" { return Err(login()); }
        let limits_error = || ("quota", "已识别 ChatGPT 登录，但暂时无法查询额度，请检查网络后重试。".into());
        writeln!(input, "{}", json!({"method":"account/rateLimits/read","id":2})).map_err(|_| protocol())?;
        let message = response(2, deadline).ok_or_else(limits_error)?;
        if let Some(error) = message.get("error") {
            if error["code"] == -32601 { return Err(protocol()); }
            let description = error["message"].as_str().unwrap_or_default().to_ascii_lowercase();
            if description.contains("unauthorized") || description.contains("log in") || description.contains("not authenticated") || description.contains("401") {
                return Err(login());
            }
            return Err(limits_error());
        }
        let result = &message["result"];
        let mut limits = result.pointer("/rateLimitsByLimitId/codex").filter(|value| value.is_object()).unwrap_or(&result["rateLimits"]).clone();
        if limits.is_object() && limits["planType"].is_null() { limits["planType"] = account["account"]["planType"].clone(); }
        quota::normalize_codex(&limits, chrono::Utc::now().to_rfc3339()).map_err(|error| ("quota", error))
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_preserves_the_actual_store_component_version() {
        assert_eq!(component_version("Codex Desktop/0.169.0-alpha.11.1 (Windows) dumb (agent_island; 0.3.9)"), Some("0.169.0-alpha.11.1"));
        assert_eq!(component_version("codex/0.165.0"), Some("0.165.0"));
        assert_eq!(component_version("codex/unknown"), None);
    }

    #[test]
    fn invalid_manual_path_does_not_prevent_other_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("codex.exe");
        // A file that Windows cannot execute exercises the launch fallback.
        fs::write(&executable, b"fixture").unwrap();
        let second = dir.path().join("another.exe");
        fs::write(&second, b"fixture").unwrap();
        let candidates = vec![
            Candidate { path: executable, source: Source::Manual, version: None },
            Candidate { path: second.clone(), source: Source::Store, version: None },
        ];
        let mut attempted = Vec::new();
        let (report, result) = try_candidates(&AppConfig::default(), candidates, &mut attempted, Instant::now() + Duration::from_secs(3));
        assert!(result.is_err());
        assert_eq!(attempted.len(), 2);
        assert_eq!(report.path, Some(second));
        assert_eq!(report.stage, Some("launch"));
    }

    #[test]
    #[ignore = "requires the current user to have the Microsoft Store desktop app and a ChatGPT login"]
    fn installed_store_component_can_read_quota() {
        let mut candidates = Vec::new();
        // Exercise the Windows package registration alone, without a running
        // process, CLI, PATH, or cached discovery as a fallback.
        windows_installations::packages(&mut candidates);
        candidates.retain(|candidate| candidate.source == Source::Store);
        assert!(!candidates.is_empty(), "no Microsoft Store Codex component found");
        let (report, result) = try_candidates(&AppConfig::default(), candidates, &mut Vec::new(), Instant::now() + Duration::from_secs(18));
        eprintln!("Store source: {:?}; component version: {:?}; stage: {:?}; message: {:?}", report.source, report.version, report.stage, report.message);
        assert!(result.is_ok(), "Store App Server could not read quota");
    }
}
