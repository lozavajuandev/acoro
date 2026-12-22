// SPDX-License-Identifier: GPL-3.0-or-later
//! Native public clients. Only the system browser sees the sign-in page.
//! Loopback codes stay in Rust and are bound to the requesting client with PKCE.
use super::{Provider, Result, http};
use oauth2::{CsrfToken, PkceCodeChallenge};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use url::Url;
use zeroize::{ZeroizeOnDrop, Zeroizing};

#[derive(Clone, Serialize, Deserialize, ZeroizeOnDrop)]
pub(crate) struct Client {
    pub(super) id: String,
    pub(super) desktop_secret: String,
    #[serde(default)]
    server: Option<String>,
}

pub(crate) struct Tokens {
    pub access: Zeroizing<String>,
    pub refresh: Option<Zeroizing<String>>,
    pub lifetime: u64,
}

impl Provider {
    pub fn client_id(self) -> Option<&'static str> {
        match self {
            Self::Gmail | Self::GoogleChat => option_env!("SIELIO_GOOGLE_CLIENT_ID"),
            Self::Teams => option_env!("SIELIO_MICROSOFT_CLIENT_ID"),
            Self::Slack => option_env!("SIELIO_SLACK_CLIENT_ID"),
            _ => None,
        }
        .filter(|s| !s.is_empty())
    }
    fn urls(self) -> Result<(&'static str, &'static str)> {
        match self {
            Self::Gmail | Self::GoogleChat => Ok((
                "https://accounts.google.com/o/oauth2/v2/auth",
                "https://oauth2.googleapis.com/token",
            )),
            Self::Teams => Ok((
                "https://login.microsoftonline.com/organizations/oauth2/v2.0/authorize",
                "https://login.microsoftonline.com/organizations/oauth2/v2.0/token",
            )),
            Self::Slack => Ok((
                "https://slack.com/oauth/v2/authorize",
                "https://slack.com/api/oauth.v2.access",
            )),
            _ => Err("invalid"),
        }
    }
    fn scope(self, target: &str) -> Result<&'static str> {
        Ok(match self {
            Self::Gmail => "https://mail.google.com/",
            Self::GoogleChat => {
                "https://www.googleapis.com/auth/chat.spaces.readonly https://www.googleapis.com/auth/chat.messages.readonly"
            }
            Self::Teams => "offline_access https://graph.microsoft.com/Chat.Read",
            Self::Slack => match target.as_bytes().first() {
                None => "channels:read,channels:history,groups:read,groups:history",
                Some(b'C') => "channels:history,groups:history",
                Some(b'G') => "groups:history,mpim:history",
                Some(b'D') => "im:history",
                _ => return Err("invalid"),
            },
            _ => return Err("invalid"),
        })
    }
}

impl Client {
    /// A public client on a server the person chose.
    pub fn hosted(server: &str, id: String) -> Result<Self> {
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        {
            return Err("setup");
        }
        Ok(Self {
            id,
            desktop_secret: String::new(),
            server: Some(super::mattermost::server(server)?),
        })
    }
    fn endpoint(&self, provider: Provider, token: bool) -> Result<String> {
        if provider.hosted() {
            let base = self.server.as_deref().ok_or("server")?;
            let path = if token { "access_token" } else { "authorize" };
            return Ok(format!("{base}/oauth/{path}"));
        }
        let (auth, exchange) = provider.urls()?;
        Ok(if token { exchange } else { auth }.to_owned())
    }
    pub fn new(provider: Provider, id: String, secret: String) -> Result<Self> {
        provider.urls()?;
        let id = if id.trim().is_empty() {
            provider.client_id().ok_or("setup")?.to_owned()
        } else {
            id.trim().to_owned()
        };
        if id.len() > 256
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        {
            return Err("setup");
        }
        if !secret.is_empty() && !matches!(provider, Provider::Gmail | Provider::GoogleChat) {
            return Err("invalid");
        }
        Ok(Self {
            id,
            desktop_secret: secret,
            server: None,
        })
    }
    fn url(
        &self,
        provider: Provider,
        target: &str,
        redirect: &str,
        state: &str,
        challenge: &str,
    ) -> Result<Url> {
        let mut url = Url::parse(&self.endpoint(provider, false)?).map_err(|_| "invalid")?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.id)
            .append_pair("response_type", "code")
            .append_pair("redirect_uri", redirect)
            .append_pair("state", state)
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256");
        if !provider.hosted() {
            url.query_pairs_mut().append_pair(
                if provider == Provider::Slack {
                    "user_scope"
                } else {
                    "scope"
                },
                provider.scope(target)?,
            );
        }
        if matches!(provider, Provider::Gmail | Provider::GoogleChat) {
            url.query_pairs_mut()
                .append_pair("access_type", "offline")
                .append_pair("prompt", "consent select_account");
        }
        Ok(url)
    }
    pub async fn authorize(&self, provider: Provider, target: &str) -> Result<Tokens> {
        let (listener, port) = listen(match provider {
            Provider::Slack => 49371,
            Provider::Mattermost => 49372,
            _ => 0,
        })
        .await?;
        let redirect = match provider {
            Provider::Slack => format!("http://localhost:{port}/callback"),
            Provider::Mattermost => super::mattermost::REDIRECT.to_owned(),
            Provider::Teams => format!("http://localhost:{port}/"),
            _ => format!("http://127.0.0.1:{port}/"),
        };
        let state = CsrfToken::new_random();
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let url = self.url(
            provider,
            target,
            &redirect,
            state.secret(),
            challenge.as_str(),
        )?;
        open(url.as_str())?;
        let code = timeout(
            Duration::from_secs(180),
            receive(listener, &redirect, state.secret()),
        )
        .await
        .map_err(|_| "timeout")??;
        self.exchange(
            provider,
            vec![
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("code_verifier", verifier.secret()),
                ("redirect_uri", &redirect),
            ],
        )
        .await
    }
    pub async fn refresh(&self, provider: Provider, token: &str) -> Result<Tokens> {
        self.exchange(
            provider,
            vec![("grant_type", "refresh_token"), ("refresh_token", token)],
        )
        .await
    }
    async fn exchange<'a>(
        &'a self,
        provider: Provider,
        mut form: Vec<(&'static str, &'a str)>,
    ) -> Result<Tokens> {
        form.push(("client_id", &self.id));
        if !self.desktop_secret.is_empty() {
            form.push(("client_secret", &self.desktop_secret));
        }
        let endpoint = self.endpoint(provider, true)?;
        let req = http::client()?.post(endpoint).form(&form);
        let data = http::response(req)
            .await
            .map_err(|e| if e == "invalid" { "grant" } else { e })?;
        tokens(provider, &data)
    }
}
fn tokens(provider: Provider, data: &Value) -> Result<Tokens> {
    let data = if provider == Provider::Slack {
        if data["ok"] != true {
            return Err("grant");
        }
        if data["authed_user"]["access_token"].is_string() {
            &data["authed_user"]
        } else if data["token_type"] == "user" {
            data
        } else {
            return Err("grant");
        }
    } else {
        data
    };
    let value = |key: &str| {
        data[key]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() < 32768 && !s.contains(char::is_control))
            .map(|s| Zeroizing::new(s.to_owned()))
    };
    Ok(Tokens {
        access: value("access_token").ok_or("grant")?,
        refresh: value("refresh_token"),
        lifetime: data["expires_in"].as_u64().unwrap_or(0).min(86400),
    })
}

#[cfg(not(test))]
pub(super) fn open(url: &str) -> Result<()> {
    webbrowser::open(url).map_err(|_| "browser")
}
#[cfg(test)]
pub(super) use crate::e2e::browser as open;

/// Waits for the browser on this computer only. Port 0 takes any that is free.
pub(super) async fn listen(port: u16) -> Result<(TcpListener, u16)> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|_| "port")?;
    let port = listener.local_addr().map_err(|_| "port")?.port();
    Ok((listener, port))
}

/// Browsers open connections they never use and any program can knock on the port, so each
/// visitor is answered on its own and none makes the real redirect wait.
pub(super) async fn receive(listener: TcpListener, redirect: &str, state: &str) -> Result<String> {
    let mut visitors = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            visitor = listener.accept(), if visitors.len() < 64 => {
                let (mut stream, peer) = visitor.map_err(|_| "port")?;
                if !peer.ip().is_loopback() {
                    continue;
                }
                let (redirect, state) = (redirect.to_owned(), Zeroizing::new(state.to_owned()));
                visitors.spawn(timeout(Duration::from_secs(3), async move {
                    respond(&mut stream, &redirect, &state).await
                }));
            }
            Some(visitor) = visitors.join_next() => {
                if let Ok(Ok(Some(answer))) = visitor {
                    return answer;
                }
            }
        }
    }
}
async fn respond(stream: &mut TcpStream, redirect: &str, state: &str) -> Option<Result<String>> {
    let mut buf = [0; 16384];
    let mut n = 0;
    loop {
        let read = stream.read(&mut buf[n..]).await.ok()?;
        if read == 0 {
            return None;
        }
        n += read;
        if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let answer = callback(std::str::from_utf8(&buf[..n]).ok()?, redirect, state);
    let (status, body) = match answer {
        Some(Ok(_)) => ("200 OK", "Vuelve a Sielio Inbox. / Return to Sielio Inbox."),
        Some(Err(_)) => ("400 Bad Request", "Acceso cancelado. / Access cancelled."),
        None => ("400 Bad Request", "Solicitud no válida. / Invalid request."),
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\n{body}"
    );
    let _ = stream.write_all(reply.as_bytes()).await;
    answer
}
fn callback(request: &str, redirect: &str, state: &str) -> Option<Result<String>> {
    let expected = Url::parse(redirect).ok()?;
    let mut lines = request.lines();
    let path = lines.next()?.strip_prefix("GET ")?.split_once(' ')?.0;
    let (route, query) = path.split_once('?')?;
    if route != expected.path() {
        return None;
    }
    let hosts: Vec<_> = lines
        .take_while(|s| !s.is_empty())
        .filter_map(|s| s.split_once(':'))
        .filter(|(k, _)| k.eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.trim())
        .collect();
    if hosts != [&expected[url::Position::BeforeHost..url::Position::AfterPort]] {
        return None;
    }
    let mut seen = false;
    let mut code = None;
    let mut denied = false;
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "state" if !seen && v == state => seen = true,
            "code" if code.is_none() && !v.is_empty() => code = Some(v.into_owned()),
            "state" | "code" => return None,
            "error" => denied = true,
            _ => {}
        }
    }
    if !seen {
        return None;
    }
    if denied {
        return Some(Err("cancelled"));
    }
    code.map(Ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn listener_ignores_unrelated_requests_and_returns_no_code_to_browser() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task =
            tokio::spawn(
                async move { receive(listener, &format!("http://{addr}/"), "sample").await },
            );
        for state in ["other", "sample"] {
            let mut socket = TcpStream::connect(addr).await.unwrap();
            socket
                .write_all(
                    format!("GET /?code=fictional&state={state} HTTP/1.1\r\nHost: {addr}\r\n\r\n")
                        .as_bytes(),
                )
                .await
                .unwrap();
            let mut output = String::new();
            socket.read_to_string(&mut output).await.unwrap();
            assert!(!output.contains("fictional"));
            assert!(output.contains("Cache-Control: no-store"));
            assert_eq!(output.starts_with("HTTP/1.1 200"), state == "sample");
        }
        assert_eq!(
            timeout(Duration::from_secs(2), task)
                .await
                .unwrap()
                .unwrap()
                .unwrap(),
            "fictional"
        );
    }

    #[test]
    fn callback_binds_host_path_and_single_state() {
        let base = "http://localhost:49371/callback";
        let parse = |path: &str, host: &str| {
            callback(
                &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"),
                base,
                "sample",
            )
        };
        let good = "/callback?state=sample&code=ok%2B1";
        assert_eq!(parse(good, "localhost:49371"), Some(Ok("ok+1".into())));
        assert_eq!(parse(good, "example.invalid"), None);
        for path in [
            "/?state=sample&code=ok",
            "/callback?state=other&code=ok",
            "/callback?state=sample&state=sample&code=ok",
            "/callback?code=ok",
        ] {
            assert_eq!(parse(path, "localhost:49371"), None);
        }
        assert_eq!(
            parse(
                "/callback?state=sample&error=access_denied",
                "localhost:49371"
            ),
            Some(Err("cancelled"))
        );
    }
    #[test]
    fn public_flows_use_pkce_and_only_user_scopes() {
        for p in [
            Provider::Slack,
            Provider::GoogleChat,
            Provider::Teams,
            Provider::Gmail,
        ] {
            let client = Client::new(p, "example".into(), String::new()).unwrap();
            let url = client
                .url(
                    p,
                    "D123456",
                    "http://localhost:1234/",
                    "sample",
                    "challenge",
                )
                .unwrap();
            assert_eq!(url.scheme(), "https");
            assert!(url.as_str().contains("code_challenge_method=S256"));
            assert!(!url.as_str().contains("client_secret"));
            if p == Provider::Slack {
                assert!(url.as_str().contains("user_scope=im%3Ahistory"))
            }
        }
    }
    #[test]
    fn mattermost_uses_the_same_server_for_the_entire_public_flow() {
        let base = "https://sample.invalid/chat";
        let provider = Provider::Mattermost;
        let client = Client::hosted(base, "sample".into()).unwrap();
        let redirect = crate::mattermost::REDIRECT;
        let url = client
            .url(provider, base, redirect, "example", "challenge")
            .unwrap();
        assert_eq!(url.host_str(), Some("sample.invalid"));
        assert_eq!(url.path(), "/chat/oauth/authorize");
        assert_eq!(
            client.endpoint(provider, true).unwrap(),
            format!("{base}/oauth/access_token")
        );
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(params["redirect_uri"], redirect);
        assert_eq!(params["code_challenge_method"], "S256");
        assert!(!params.contains_key("client_secret"));
        assert!(client.desktop_secret.is_empty());
        assert!(Client::hosted(base, "sample&other".into()).is_err());
    }
    #[test]
    fn slack_channel_picker_does_not_request_direct_messages() {
        let scopes = Provider::Slack
            .scope("")
            .unwrap()
            .split(',')
            .collect::<Vec<_>>();
        assert_eq!(
            scopes,
            [
                "channels:read",
                "channels:history",
                "groups:read",
                "groups:history"
            ]
        );
    }
    #[test]
    fn slack_uses_only_the_user_grant() {
        let result=tokens(Provider::Slack,&serde_json::json!({"ok":true,"access_token":"wrong","authed_user":{"access_token":"example","refresh_token":"next"}})).unwrap();
        assert_eq!(result.access.as_str(), "example");
        assert_eq!(result.refresh.unwrap().as_str(), "next");
        assert!(
            tokens(
                Provider::Slack,
                &serde_json::json!({"ok":true,"token_type":"bot","access_token":"wrong"})
            )
            .is_err()
        );
    }
}
