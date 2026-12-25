use crate::{model::*, secrets};
use chrono::Utc;
use base64::Engine;
use mailparse::{MailHeaderMap, ParsedMail};
use std::{collections::HashMap, net::{TcpStream, ToSocketAddrs}, time::{Duration, Instant}};
pub(crate) type Session = imap::Session<native_tls::TlsStream<TcpStream>>;

fn connect(account: &MailAccount, provided: Option<&str>) -> Result<Session, String> {
    connect_inner(account, provided, None)
}
pub(crate) fn connect_monitored(account: &MailAccount, control: &crate::mail_watch::WatchControl) -> Result<Session, String> {
    connect_inner(account, None, Some(control))
}
fn connect_inner(account: &MailAccount, provided: Option<&str>, control: Option<&crate::mail_watch::WatchControl>) -> Result<Session, String> {
    account.validate()?;
    let password = match provided.filter(|value| !value.is_empty()) { Some(value) => value.to_string(), None => secrets::get(&format!("mail:{}", account.id))?.ok_or("请填写邮箱密码或授权码")? };
    let addresses = (account.host.as_str(), account.port).to_socket_addrs().map_err(|_| "无法解析 IMAP 服务器地址")?;
    let started = Instant::now(); let mut socket = None;
    for address in addresses.take(4) {
        if started.elapsed() > Duration::from_secs(12) { break; }
        if let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_secs(4)) { socket = Some(stream); break; }
    }
    let stream = socket.ok_or("无法连接 IMAP 服务器，请检查地址和端口")?;
    if let Some(control) = control {
        let mut socket = control.socket.lock().map_err(|_| "监听连接已取消")?;
        if control.cancelled.load(std::sync::atomic::Ordering::Relaxed) { return Err("监听已取消".into()); }
        *socket = Some(stream.try_clone().map_err(|_| "无法建立监听连接")?);
    }
    stream.set_read_timeout(Some(Duration::from_secs(12))).map_err(|_| "无法设置 IMAP 超时")?;
    stream.set_write_timeout(Some(Duration::from_secs(12))).map_err(|_| "无法设置 IMAP 超时")?;
    let tls = native_tls::TlsConnector::new().map_err(|_| "无法初始化 TLS")?;
    let client = if account.security == "STARTTLS" {
        // Upgrade the timed TCP connection before any credentials are transmitted.
        use std::io::{BufRead, Read, Write};
        let mut reader = std::io::BufReader::new(stream); let mut line = String::new();
        reader.by_ref().take(8193).read_line(&mut line).map_err(|_| "IMAP 服务器未正确响应")?;
        if line.len() > 8192 || !line.starts_with("* OK") { return Err("IMAP 服务器未正确响应".into()); }
        reader.get_mut().write_all(b"ai-starttls STARTTLS\r\n").map_err(|_| "无法发送 STARTTLS")?;
        reader.get_mut().flush().map_err(|_| "无法发送 STARTTLS")?;
        let mut accepted = false;
        for _ in 0..32 {
            line.clear(); reader.by_ref().take(8193).read_line(&mut line).map_err(|_| "STARTTLS 响应超时")?;
            if line.len() > 8192 || line.is_empty() { return Err("STARTTLS 响应无效".into()); }
            if line.starts_with("ai-starttls ") { accepted = line.to_ascii_uppercase().starts_with("AI-STARTTLS OK"); break; }
        }
        if !accepted { return Err("服务器拒绝 STARTTLS，请检查端口和加密方式".into()); }
        let plain = reader.into_inner();
        let secure = tls.connect(&account.host, plain).map_err(|_| "STARTTLS 握手失败，请检查加密方式与证书")?;
        let mut client = imap::Client::new(secure); client.greeting_read = true; client
    } else {
        let secure = tls.connect(&account.host, stream).map_err(|_| "TLS 握手失败，请检查加密方式与服务器证书")?;
        let mut client = imap::Client::new(secure);
        client.read_greeting().map_err(|_| "IMAP 服务器未正确响应")?; client
    };
    let mut session = client.login(if account.username.is_empty() { &account.email } else { &account.username }, &password).map_err(|_| "邮箱登录失败，请检查用户名和密码／授权码".to_string())?;
    identify(&mut session, &account.host)?;
    Ok(session)
}
fn identify<T: std::io::Read + std::io::Write>(session: &mut imap::Session<T>, host: &str) -> Result<(), String> {
    let netease = ["163.com", "126.com", "188.com", "yeah.net"].iter().any(|domain| host.eq_ignore_ascii_case(domain) || host.to_ascii_lowercase().ends_with(&format!(".{domain}")));
    let supported = session.capabilities().map_err(|_| "无法读取 IMAP 服务器能力")?.has_str("ID");
    if supported || netease {
        session.run_command_and_check_ok(concat!("ID (\"name\" \"Agent Island\" \"version\" \"", env!("CARGO_PKG_VERSION"), "\" \"vendor\" \"LazyCat\")")).map_err(|_| "服务器拒绝客户端身份声明，请确认已开启 IMAP 服务")?;
    }
    Ok(())
}
fn inbox_error(stage: &str, error: imap::error::Error) -> String {
    let detail = error.to_string();
    if detail.to_ascii_lowercase().contains("unsafe login") { return "网易邮箱拒绝收信（Unsafe Login）。已发送客户端身份，请在网易网页版确认 IMAP 服务和客户端授权状态。".into(); }
    format!("{stage}：{}", detail.chars().filter(|character| !character.is_control()).take(200).collect::<String>())
}
pub fn test(account: &MailAccount, password: Option<&str>) -> Result<(), String> {
    let mut session = connect(account, password)?;
    session.examine("INBOX").map_err(|error| inbox_error("已登录，但无法读取收件箱", error))?;
    let _ = session.logout(); Ok(())
}
fn part_text(part: &ParsedMail<'_>, mime: &str) -> Option<String> {
    if part.get_content_disposition().disposition == mailparse::DispositionType::Attachment { return None; }
    if part.ctype.mimetype == mime { return part.get_body().ok(); }
    part.subparts.iter().find_map(|child| part_text(child, mime))
}
fn inline_images(part: &ParsedMail<'_>, images: &mut HashMap<String, String>, budget: &mut usize) {
    if ["image/png", "image/jpeg", "image/gif", "image/webp"].contains(&part.ctype.mimetype.as_str()) {
        if let (Some(id), Ok(bytes)) = (part.headers.get_first_value("Content-ID"), part.get_body_raw()) {
            if bytes.len() <= 512_000 && bytes.len() <= *budget {
                *budget -= bytes.len();
                images.insert(id.trim().trim_matches(['<', '>']).to_string(), format!("data:{};base64,{}", part.ctype.mimetype, base64::engine::general_purpose::STANDARD.encode(bytes)));
            }
        }
    }
    for child in &part.subparts { inline_images(child, images, budget); }
}
pub fn parse_message(raw: &[u8], account_id: &str, uid_validity: u32, uid: u32, received_at: String, read: bool) -> Result<MailMessage, String> {
    let parsed = mailparse::parse_mail(raw).map_err(|_| "无法解析邮件内容")?;
    let from = parsed.headers.get_first_value("From").unwrap_or_default();
    let address = mailparse::addrparse(&from).ok().and_then(|addresses| addresses.iter().find_map(|address| match address { mailparse::MailAddr::Single(single) => Some(single.clone()), mailparse::MailAddr::Group(group) => group.addrs.first().cloned() }));
    let sender_address = address.as_ref().map(|value| value.addr.clone()).unwrap_or_default();
    let sender = address.and_then(|value| value.display_name.filter(|name| !name.is_empty())).unwrap_or_else(|| if sender_address.is_empty() { "未知发件人".into() } else { sender_address.clone() });
    let html = part_text(&parsed, "text/html");
    let html_text = html.as_ref().map(|html| html2text::from_read(html.as_bytes(), 90));
    let text = part_text(&parsed, "text/plain").filter(|text| !text.trim().is_empty()).or_else(|| html_text.clone()).unwrap_or_default();
    let verification_text = html_text.filter(|html| html != &text).map(|text| text.chars().take(100_000).collect());
    let mut images = HashMap::new(); inline_images(&parsed, &mut images, &mut 2_000_000);
    Ok(MailMessage { id: format!("{account_id}:{uid_validity}:{uid}"), account_id: account_id.into(), sender, sender_address, subject: parsed.headers.get_first_value("Subject").filter(|text| !text.is_empty()).unwrap_or_else(|| "（无主题）".into()), text: text.chars().take(100_000).collect(), html, verification_text, inline_images: images, received_at, read })
}
pub fn fetch(account: &MailAccount) -> Result<Vec<MailMessage>, String> {
    let mut session = connect(account, None)?;
    let mailbox = session.examine("INBOX").map_err(|error| inbox_error("无法读取收件箱", error))?;
    if mailbox.exists == 0 { let _ = session.logout(); return Ok(vec![]); }
    let validity = mailbox.uid_validity.ok_or("服务器未提供 UIDVALIDITY，无法安全识别邮件")?;
    let start = mailbox.exists.saturating_sub(29).max(1);
    let metadata = session.fetch(format!("{start}:*"), "(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER])").map_err(|_| "读取邮件列表失败")?;
    let mut rows = Vec::new(); let mut body_uids = Vec::new(); let mut budget = 8_000_000u32;
    for item in metadata.iter().rev() {
        let Some(uid) = item.uid else { continue; };
        let size = item.size.unwrap_or(u32::MAX);
        if size <= 2_000_000 && size <= budget { budget -= size; body_uids.push(uid.to_string()); }
        let read = item.flags().iter().any(|flag| *flag == imap::types::Flag::Seen);
        rows.push((uid, item.header().unwrap_or_default().to_vec(), item.internal_date().map(|date| date.to_rfc3339()).unwrap_or_else(|| Utc::now().to_rfc3339()), read));
    }
    let mut bodies = HashMap::new();
    if !body_uids.is_empty() {
        let messages = session.uid_fetch(body_uids.join(","), "(UID BODY.PEEK[])").map_err(|_| "读取邮件正文失败")?;
        for item in messages.iter() { if let (Some(uid), Some(body)) = (item.uid, item.body()) { bodies.insert(uid, body.to_vec()); } }
    }
    let mut messages = Vec::new();
    for (uid, header, received, read) in rows {
        let body = bodies.get(&uid);
        if let Ok(mut message) = parse_message(body.map(Vec::as_slice).unwrap_or(&header), &account.id, validity, uid, received, read) {
            if body.is_none() { message.text = "这封邮件较大，当前仅显示邮件摘要。请使用邮箱客户端查看完整正文和附件。".into(); }
            messages.push(message);
        }
    }
    let _ = session.logout(); Ok(messages)
}
pub fn set_read(account: &MailAccount, id: &str, read: bool) -> Result<(), String> {
    let parts: Vec<_> = id.split(':').collect();
    if parts.len() != 3 || parts[0] != account.id { return Err("邮件标识无效".into()); }
    let validity: u32 = parts[1].parse().map_err(|_| "邮件标识无效")?;
    let uid: u32 = parts[2].parse().map_err(|_| "邮件标识无效")?;
    if uid == 0 { return Err("邮件标识无效".into()); }
    let mut session = connect(account, None)?;
    let mailbox = session.select("INBOX").map_err(|error| inbox_error("无法打开收件箱", error))?;
    if mailbox.uid_validity != Some(validity) { return Err("收件箱已变化，请刷新邮件列表后重试".into()); }
    session.uid_store(uid.to_string(), if read { "+FLAGS.SILENT (\\Seen)" } else { "-FLAGS.SILENT (\\Seen)" }).map_err(|_| "无法更新邮件已读状态")?;
    let _ = session.logout(); Ok(())
}
pub fn mark_all_read(account: &MailAccount) -> Result<usize, String> {
    let mut session = connect(account, None)?;
    let result = mark_session_read(&mut session);
    let _ = session.logout(); result
}
fn mark_session_read<T: std::io::Read + std::io::Write>(session: &mut imap::Session<T>) -> Result<usize, String> {
    session.select("INBOX").map_err(|error| inbox_error("无法打开收件箱", error))?;
    let uids = session.uid_search("UNSEEN").map_err(|_| "无法获取未读邮件")?;
    let ids: Vec<_> = uids.iter().map(u32::to_string).collect();
    for chunk in ids.chunks(500) {
        session.uid_store(chunk.join(","), "+FLAGS.SILENT (\\Seen)").map_err(|_| "无法清除未读状态，请刷新后重试")?;
    }
    Ok(ids.len())
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn steam_html_code_and_separate_digit_cells_reach_the_recognizer_as_text() {
        let raw = "From: Steam <noreply@example.com>\r\nSubject: Steam Guard\r\nContent-Type: multipart/alternative; boundary=x\r\n\r\n--x\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nUse an HTML mail client.\r\n--x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>此处是您访问账户所需的 Steam 令牌验证码：</p><table><tr><td>请求来自</td></tr><tr><td>California, 美国</td></tr><tr><td><strong>YFRDP</strong></td></tr></table><p>Other verification code:</p><table><tr><td>1</td><td>2</td><td>3</td><td>4</td><td>5</td><td>6</td></tr></table>\r\n--x--";
        let mail = parse_message(raw.as_bytes(), "work", 1, 2, "date".into(), true).unwrap();
        assert!(!mail.text.contains("YFRDP"));
        let extracted = mail.verification_text.unwrap();
        assert!(extracted.contains("YFRDP")); assert!(extracted.contains("验证码"));
        assert!(extracted.contains('1') && extracted.contains('6')); assert!(!extracted.contains("<td>"));
        assert!(mail.read);
    }
    #[test] fn extracts_html_verification_text_even_when_plain_alternative_omits_code() {
        let raw = "From: Epic Games <noreply@example.com>\r\nSubject: 您的安全码\r\nContent-Type: multipart/alternative; boundary=x\r\n\r\n--x\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n请使用支持 HTML 的客户端查看邮件。\r\n--x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<h1>您的安全码</h1><p>请使用此代码完成您的密码重置：</p><table><tr><td><strong>482913</strong><p>该安全码有效时间为 10 分钟。</p></td></tr></table>\r\n--x--";
        let message = parse_message(raw.as_bytes(), "work", 1, 2, "date".into(), true).unwrap();
        assert!(!message.text.contains("482913"));
        let extracted = message.verification_text.unwrap();
        assert!(extracted.contains("482913")); assert!(extracted.contains("有效时间为 10 分钟"));
        assert!(!extracted.contains("<table>")); assert!(message.read);
    }
    #[test] fn identifies_before_opening_netease_inbox_and_marks_only_seen() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap(); stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            stream.write_all(b"* OK Mock IMAP\r\n").unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap()); let mut commands = Vec::new();
            loop {
                let mut line = String::new(); if reader.read_line(&mut line).unwrap() == 0 { break; }
                let (tag, command) = line.trim_end().split_once(' ').unwrap(); commands.push(command.to_string());
                let response = if command == "CAPABILITY" { "* CAPABILITY IMAP4rev1 ID\r\n" } else if command.starts_with("ID ") { "* ID (\"name\" \"Mock\")\r\n" } else if command.starts_with("SELECT ") { "* 2 EXISTS\r\n* OK [UIDVALIDITY 1] ids\r\n" } else if command == "UID SEARCH UNSEEN" { "* SEARCH 10 20\r\n" } else { "" };
                stream.write_all(format!("{response}{tag} OK complete\r\n").as_bytes()).unwrap();
                if command.starts_with("UID STORE ") { break; }
            }
            commands
        });
        let mut client = imap::Client::new(TcpStream::connect(address).unwrap()); client.read_greeting().unwrap();
        let mut session = client.login("test@example.com", "test-only").unwrap(); identify(&mut session, "imap.163.com").unwrap();
        assert_eq!(mark_session_read(&mut session).unwrap(), 2);
        let commands = server.join().unwrap();
        let id = commands.iter().position(|command| command.starts_with("ID ")).unwrap();
        let select = commands.iter().position(|command| command.starts_with("SELECT ")).unwrap();
        assert!(id < select); assert!(commands[id].contains("Agent Island"));
        let store = commands.last().unwrap(); assert!(store.ends_with("+FLAGS.SILENT (\\Seen)")); assert!(!store.contains("Deleted"));
        assert!(store.contains("10") && store.contains("20"));
    }
    #[test] fn preserves_inline_raster_images_with_original_html() {
        let raw = b"Content-Type: multipart/related; boundary=x\r\n\r\n--x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<table><tr><td><img src=\"cid:logo\"></td></tr></table>\r\n--x\r\nContent-Type: image/png\r\nContent-ID: <logo>\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw==\r\n--x--";
        let message = parse_message(raw, "a", 1, 2, "date".into(), false).unwrap();
        assert!(message.html.unwrap().contains("<table>")); assert_eq!(message.inline_images["logo"], "data:image/png;base64,iVBORw==");
    }
    #[test] fn mime_headers_and_html_are_decoded_without_loading_remote_images() {
        let raw = b"From: =?UTF-8?B?6K6+6K6h57uE?= <design@example.com>\r\nSubject: =?UTF-8?B?6aqM6K+B56CB?=\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Code: <b>482913</b></p><img src=\"https://example.com/tracker\">";
        let message = parse_message(raw, "work", 10, 20, "2026-11-08T00:00:00Z".into(), false).unwrap();
        assert_eq!(message.id, "work:10:20"); assert_eq!(message.subject, "验证码"); assert!(message.text.contains("482913")); assert!(!message.text.contains("<img")); assert!(!message.read);
        assert!(message.html.unwrap().contains("<b>482913</b>"));
    }
    #[test] fn plaintext_is_preferred_in_alternative_mail() {
        let raw = b"From: Account <account@example.com>\r\nSubject: Login\r\nContent-Type: multipart/alternative; boundary=x\r\n\r\n--x\r\nContent-Type: text/plain\r\n\r\nOTP: 123456\r\n--x\r\nContent-Type: text/html\r\n\r\n<b>html version</b>\r\n--x--";
        let message = parse_message(raw, "a", 1, 2, "date".into(), true).unwrap(); assert!(message.text.contains("123456")); assert!(!message.text.contains("html version")); assert!(message.html.unwrap().contains("<b>html version</b>"));
    }
}
