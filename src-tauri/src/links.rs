fn web_url(value: &str) -> Result<reqwest::Url, String> {
    if value.len() > 16384 || value.chars().any(char::is_control) { return Err("网页链接无效".into()); }
    let url = reqwest::Url::parse(value.trim()).map_err(|_| "网页链接无效")?;
    if !["http", "https"].contains(&url.scheme()) || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() { return Err("仅支持 HTTP 或 HTTPS 网页链接".into()); }
    Ok(url)
}

#[tauri::command]
pub fn open_mail_link(url: String) -> Result<(), String> {
    let url = web_url(&url)?;
    #[cfg(windows)] {
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let action: Vec<u16> = "open\0".encode_utf16().collect();
        let address: Vec<u16> = url.as_str().encode_utf16().chain(Some(0)).collect();
        let result = unsafe { ShellExecuteW(std::ptr::null_mut(), action.as_ptr(), address.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
        if result as isize <= 32 { return Err("无法打开默认浏览器，请检查 Windows 默认浏览器设置".into()); }
        Ok(())
    }
    #[cfg(not(windows))] { let _ = url; Err("当前仅支持 Windows 默认浏览器".into()) }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn accepts_only_web_pages_without_credentials_or_control_characters() {
        for value in ["https://example.com/path?a=1&b=2#part", "http://example.com:8080/", "https://例子.测试/帮助"] { assert!(web_url(value).is_ok()); }
        for value in ["javascript:alert(1)", "file:///C:/Windows/test.exe", "data:text/html,example", "ms-settings:test", "mailto:test@example.com", "https://user:pass@example.com/", "https://example.com/\nfile.exe", "https://example.com/\0test", "not a link", "//example.com"] { assert!(web_url(value).is_err(), "{value}"); }
        assert!(web_url(&format!("https://example.com/{}", "a".repeat(16384))).is_err());
    }
}
