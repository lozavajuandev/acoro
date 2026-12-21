// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use mailparse::{DispositionType, MailHeaderMap, ParsedMail};
use std::{
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};

const HOST: &str = "imap.gmail.com";
// EXAMINE + PEEK keeps remote flags intact. Never load inline images or render email HTML.
const QUERY: &str = "(UID INTERNALDATE BODY.PEEK[]<0.65536>)";

struct Xoauth<'a>(&'a str, &'a str);
impl imap::Authenticator for Xoauth<'_> {
    type Response = String;
    fn process(&self, challenge: &[u8]) -> String {
        if challenge.is_empty() {
            format!("user={}\x01auth=Bearer {}\x01\x01", self.0, self.1)
        } else {
            String::new()
        }
    }
}

pub(super) async fn address(access: &str) -> Result<String> {
    let req = http::client()?
        .get("https://gmail.googleapis.com/gmail/v1/users/me/profile")
        .bearer_auth(access);
    http::response(req).await?["emailAddress"]
        .as_str()
        .map(str::to_owned)
        .ok_or("format")
}

pub(super) async fn read(
    address: String,
    password: Zeroizing<String>,
    oauth: bool,
) -> Result<Vec<Event>> {
    tokio::time::timeout(
        Duration::from_secs(30),
        tokio::task::spawn_blocking(move || fetch(&address, &password, oauth)),
    )
    .await
    .map_err(|_| "network")?
    .map_err(|_| "network")?
}
fn fetch(address: &str, password: &str, oauth: bool) -> Result<Vec<Event>> {
    let timeout = Duration::from_secs(8);
    let socket = (HOST, 993)
        .to_socket_addrs()
        .map_err(|_| "network")?
        .find_map(|a| TcpStream::connect_timeout(&a, timeout).ok())
        .ok_or("network")?;
    socket
        .set_read_timeout(Some(timeout))
        .map_err(|_| "network")?;
    socket
        .set_write_timeout(Some(timeout))
        .map_err(|_| "network")?;
    let tls = native_tls::TlsConnector::new()
        .map_err(|_| "network")?
        .connect(HOST, socket)
        .map_err(|_| "network")?;
    let mut imap = imap::Client::new(tls);
    imap.read_greeting().map_err(|_| "network")?;
    let password = Zeroizing::new(password.replace(' ', ""));
    let mut session = if oauth {
        imap.authenticate("XOAUTH2", &Xoauth(address, &password))
    } else {
        imap.login(address, password.as_str())
    }
    .map_err(|_| "auth")?;
    let mailbox = session.examine("INBOX").map_err(|_| "auth")?;
    let mut events = Vec::new();
    if mailbox.exists > 0 {
        let start = mailbox.exists.saturating_sub(14).max(1);
        let results = session
            .fetch(format!("{start}:*"), QUERY)
            .map_err(|_| "network")?;
        for mail in results.iter() {
            let id = format!(
                "{}-{}",
                mailbox.uid_validity.ok_or("format")?,
                mail.uid.ok_or("format")?
            );
            let time = mail.internal_date().ok_or("format")?.to_rfc3339();
            let raw = mail.body().ok_or("format")?;
            events.extend(parse(&id, &time, raw)?);
        }
    }
    let _ = session.logout();
    Ok(events)
}
fn plain(mail: &ParsedMail<'_>) -> Option<String> {
    if mail.get_content_disposition().disposition == DispositionType::Attachment {
        return None;
    }
    if mail.ctype.mimetype == "text/plain" {
        return mail.get_body().ok();
    }
    mail.subparts.iter().find_map(plain)
}
fn parse(id: &str, at: &str, raw: &[u8]) -> Result<Vec<Event>> {
    let mail = mailparse::parse_mail(raw).map_err(|_| "format")?;
    let from = mail
        .headers
        .get_first_value("From")
        .unwrap_or_else(|| "Gmail".into());
    let subject = mail
        .headers
        .get_first_value("Subject")
        .unwrap_or_else(|| "—".into());
    let body = plain(&mail)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| subject.clone());
    Ok(vec![
        conversation(id, ConversationKind::Mail, &subject),
        message(
            id,
            id,
            &from,
            &body.chars().take(6000).collect::<String>(),
            at,
        ),
    ])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gmail_is_read_only_and_ignores_html() {
        assert!(QUERY.contains("BODY.PEEK[]"));
        let input=b"From: Example <a@example.invalid>\r\nSubject: Sample\r\nContent-Type: text/html\r\n\r\n<img src='https://example.invalid/track'>";
        let events = parse("42", "2026-01-01T00:00:00Z", input).unwrap();
        let Event::MessageUpsert(m) = &events[1] else {
            panic!()
        };
        assert_eq!(m.body.text, "Sample");
    }
}
