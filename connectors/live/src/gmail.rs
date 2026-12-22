// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use mailparse::{DispositionType, MailAddr, MailHeader, MailHeaderMap, ParsedMail};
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
    #[cfg(not(test))]
    let server = (HOST, 993);
    #[cfg(test)]
    let server = e2e::mail_address();
    let socket = server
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
    let mut tls = native_tls::TlsConnector::builder();
    #[cfg(test)]
    tls.add_root_certificate(e2e::authority());
    let tls = tls
        .min_protocol_version(Some(native_tls::Protocol::Tlsv12))
        .build()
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
            let (Some(time), Some(raw)) = (mail.internal_date(), mail.body()) else {
                continue;
            };
            events.extend(parse(&id, address, &time.to_rfc3339(), raw));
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
/// The addresses of a header, in lower case.
fn addresses(headers: &[MailHeader<'_>], name: &str) -> Vec<String> {
    let mut found = vec![];
    for header in headers.get_all_headers(name) {
        let Ok(list) = mailparse::addrparse_header(header) else {
            continue;
        };
        for entry in list.iter() {
            match entry {
                MailAddr::Single(one) => found.push(one.addr.to_lowercase()),
                MailAddr::Group(group) => {
                    found.extend(group.addrs.iter().map(|one| one.addr.to_lowercase()))
                }
            }
        }
    }
    found
}
fn is_bulk(headers: &[MailHeader<'_>]) -> bool {
    ["List-Id", "List-Unsubscribe"]
        .iter()
        .any(|name| headers.get_first_header(name).is_some())
        || headers
            .get_first_value("Precedence")
            .is_some_and(|v| ["bulk", "list", "junk"].contains(&v.trim().to_lowercase().as_str()))
}
/// Anyone can send any bytes here. A mail that cannot be read whole still shows who sent it and
/// its subject, and never stops the others.
fn parse(id: &str, me: &str, at: &str, raw: &[u8]) -> Vec<Event> {
    let whole = mailparse::parse_mail(raw).ok();
    let Ok((headers, _)) = mailparse::parse_headers(raw) else {
        return vec![];
    };
    // The whole header, address included: a display name alone can say anything.
    let from = headers
        .get_first_value("From")
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "Gmail".into());
    let subject = headers
        .get_first_value("Subject")
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "—".into());
    let body = whole
        .as_ref()
        .and_then(plain)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| subject.clone());
    let mut to = addresses(&headers, "To");
    to.extend(addresses(&headers, "Cc"));
    let author = addresses(&headers, "From").into_iter().next();
    // `from_me` stays false even when the sender is this address: anyone can write it, and it
    // would turn the lamp off.
    vec![
        conversation(id, ConversationKind::Mail, &subject),
        Event::MessageUpsert(MessageUpsert {
            author_name: Some(from.clone()),
            to_me: to.iter().any(|a| a.eq_ignore_ascii_case(me)),
            recipient_count: u32::try_from(to.len()).ok(),
            bulk: is_bulk(&headers),
            ..upsert(
                id,
                id,
                author.as_deref().unwrap_or(&from),
                &body.chars().take(6000).collect::<String>(),
                at,
            )
        }),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gmail_is_read_only_and_ignores_html() {
        assert!(QUERY.contains("BODY.PEEK[]"));
        let input=b"From: Example <a@example.invalid>\r\nSubject: Sample\r\nContent-Type: text/html\r\n\r\n<img src='https://example.invalid/track'>";
        let events = parse("42", "me@example.invalid", "2026-01-01T00:00:00Z", input);
        let Event::MessageUpsert(m) = &events[1] else {
            panic!()
        };
        assert_eq!(m.body.text, "Sample");
    }
    #[test]
    fn a_forged_sender_never_passes_for_the_person() {
        let input = b"From: ME <me@example.invalid>\r\nTo: Me@Example.invalid\r\n\r\nHi";
        let events = parse("1", "me@example.invalid", "2026-01-01T00:00:00Z", input);
        let Event::MessageUpsert(m) = &events[1] else {
            panic!()
        };
        assert!(!m.from_me && m.to_me);
        assert_eq!(m.author, "me@example.invalid");
    }
}
