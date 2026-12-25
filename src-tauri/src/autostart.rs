use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

pub fn set_enabled(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if !enabled {
        return app.autolaunch().disable().map_err(|_| "无法关闭开机启动".into());
    }
    #[cfg(windows)]
    {
        register_for_current_user(&app.package_info().name)
    }
    #[cfg(not(windows))]
    {
        app.autolaunch().enable().map_err(|_| "无法启用开机启动".into())
    }
}

#[cfg(windows)]
fn register_for_current_user(name: &str) -> Result<(), String> {
    use windows_registry::CURRENT_USER;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let exe = std::env::current_exe().map_err(|_| "无法定位当前安装版")?;
    let path = exe.to_str().ok_or("安装路径无法用于开机启动")?;
    let command = windows_command(path);
    let run = CURRENT_USER.create(RUN).map_err(|_| "无法读取 Windows 启动项")?;
    if run.get_string(name).ok().as_deref() != Some(command.as_str()) {
        // Keep Windows' Startup Apps approval and policy settings separate.
        run.set_string(name, command).map_err(|_| "无法写入 Windows 启动项")?;
    }
    Ok(())
}

#[cfg(windows)]
fn windows_command(exe: &str) -> String {
    format!("\"{exe}\"")
}

#[cfg(all(windows, test))]
mod tests {
    use super::*;
    use std::slice;
    use windows_sys::Win32::{Foundation::LocalFree, UI::Shell::CommandLineToArgvW};

    #[test]
    fn windows_parses_an_install_path_with_spaces_as_one_argument() {
        for path in [r"F:\Agent Island\agent-island.exe", r"C:\应用 软件\Agent Island\agent-island.exe"] {
            let command: Vec<u16> = windows_command(path).encode_utf16().chain(Some(0)).collect();
            let mut count = 0;
            let argv = unsafe { CommandLineToArgvW(command.as_ptr(), &mut count) };
            assert!(!argv.is_null());
            let parsed = unsafe {
                let first = *argv;
                let len = (0..).take_while(|offset| *first.add(*offset) != 0).count();
                let result = String::from_utf16_lossy(slice::from_raw_parts(first, len));
                LocalFree(argv.cast());
                result
            };
            assert_eq!(count, 1);
            assert_eq!(parsed, path);
        }
    }
}
