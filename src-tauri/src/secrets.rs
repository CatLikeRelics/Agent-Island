#[cfg(windows)]
mod platform {
    use windows_sys::Win32::{Foundation::{GetLastError, ERROR_NOT_FOUND}, Security::Credentials::*};
    fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() }
    fn target(key: &str) -> Vec<u16> { wide(&format!("AgentIsland:{key}")) }
    pub fn set(key: &str, secret: &str) -> Result<(), String> {
        let mut name = target(key); let mut user = wide("Agent Island");
        let mut bytes: Vec<u8> = secret.encode_utf16().flat_map(u16::to_le_bytes).collect();
        if bytes.is_empty() || bytes.len() > 2560 { return Err("凭据为空或过长".into()); }
        let mut credential: CREDENTIALW = unsafe { std::mem::zeroed() };
        credential.Type = CRED_TYPE_GENERIC; credential.TargetName = name.as_mut_ptr();
        credential.CredentialBlobSize = bytes.len() as u32; credential.CredentialBlob = bytes.as_mut_ptr();
        credential.Persist = CRED_PERSIST_LOCAL_MACHINE; credential.UserName = user.as_mut_ptr();
        let result = unsafe { CredWriteW(&credential, 0) }; bytes.fill(0);
        if result == 0 { Err("无法保存到 Windows 凭据管理器".into()) } else { Ok(()) }
    }
    pub fn get(key: &str) -> Result<Option<String>, String> {
        let name = target(key); let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
        if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
            return if unsafe { GetLastError() } == ERROR_NOT_FOUND { Ok(None) } else { Err("无法读取 Windows 凭据管理器".into()) };
        }
        if raw.is_null() { return Err("凭据格式无效".into()); }
        let secret = unsafe {
            let value = &*raw;
            let decoded = if value.CredentialBlobSize == 0 { Ok(String::new()) }
            else if value.CredentialBlob.is_null() || value.CredentialBlobSize > 2560 || value.CredentialBlobSize % 2 != 0 { Err("凭据格式无效".to_string()) }
            else {
                let bytes = std::slice::from_raw_parts(value.CredentialBlob, value.CredentialBlobSize as usize);
                let mut words: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
                let decoded = String::from_utf16(&words).map_err(|_| "凭据格式无效".to_string()); words.fill(0); decoded
            };
            CredFree(raw.cast()); decoded
        }?;
        Ok((!secret.is_empty()).then_some(secret))
    }
    pub fn delete(key: &str) -> Result<(), String> {
        let name = target(key);
        if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 || unsafe { GetLastError() } == ERROR_NOT_FOUND { Ok(()) } else { Err("无法移除 Windows 凭据".into()) }
    }
}
#[cfg(windows)] pub use platform::*;
#[cfg(not(windows))] pub fn set(_: &str, _: &str) -> Result<(), String> { Err("当前版本仅支持 Windows".into()) }
#[cfg(not(windows))] pub fn get(_: &str) -> Result<Option<String>, String> { Ok(None) }
#[cfg(not(windows))] pub fn delete(_: &str) -> Result<(), String> { Ok(()) }

#[cfg(all(test, windows))] mod tests {
    use super::*;
    #[test] fn windows_credentials_round_trip_and_delete() {
        let key = format!("test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        struct Cleanup(String); impl Drop for Cleanup { fn drop(&mut self) { let _ = delete(&self.0); } }
        let _cleanup = Cleanup(key.clone());
        assert!(get(&key).unwrap().is_none()); set(&key, "demo-测试-credential").unwrap();
        assert_eq!(get(&key).unwrap().as_deref(), Some("demo-测试-credential")); delete(&key).unwrap(); assert!(get(&key).unwrap().is_none());
    }
}
