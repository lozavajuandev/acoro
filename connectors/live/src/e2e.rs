// SPDX-License-Identifier: GPL-3.0-or-later
//! Red and blue team tests of the whole path: provider → TLS → connector → encrypted inbox.
//!
//! One local server plays every provider behind a throwaway certificate authority. In this
//! crate's tests every client resolves the providers' names to it (see [`route`]), so the real
//! URLs and the real TLS policy run and nothing leaves the computer. The credential a test uses
//! names the scenario the server plays.
use super::*;
use acoro_core::{
    ConnectionStatus as Status, ConversationRow, GroupKind, Lamp, OutboxState, Snapshot,
};
use oauth2::{PkceCodeChallenge, PkceCodeVerifier};
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use std::{
    io::{Read as _, Write as _},
    net::SocketAddr,
    sync::{LazyLock, Mutex as StdMutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use tokio_rustls::{TlsAcceptor, rustls};
use url::Url;
use vault::Memory;

const HOSTS: [&str; 12] = [
    "mm.test",
    "evil.test",
    "slack.com",
    "oauth2.googleapis.com",
    "chat.googleapis.com",
    "gmail.googleapis.com",
    "login.microsoftonline.com",
    "graph.microsoft.com",
    "api.openai.com",
    "api.anthropic.com",
    "imap.gmail.com",
    SIELIO,
];
const SIELIO: &str = "sielio-account.sielio.workers.dev";
const MM: &str = "https://mm.test";

// ---------------------------------------------------------------- the hostile internet

#[derive(Clone, Debug)]
struct Hit {
    method: String,
    host: String,
    path: String,
    token: String,
    body: String,
}
impl Hit {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_default()
    }
    fn form(&self, key: &str) -> String {
        url::form_urlencoded::parse(self.body.as_bytes())
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    }
}
struct Grant {
    client: String,
    redirect: String,
    challenge: String,
}
struct World {
    web: SocketAddr,
    mail: SocketAddr,
    ca: Vec<u8>,
    hits: StdMutex<Vec<Hit>>,
    grants: StdMutex<HashMap<String, Grant>>,
    /// The only refresh token that works for each client. Each use replaces it.
    refresh: StdMutex<HashMap<String, String>>,
}
static WORLD: LazyLock<World> = LazyLock::new(|| {
    let (tls, ca) = certificates();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async move {
            let web = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mail = TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send([&web, &mail].map(|l| l.local_addr().unwrap()))
                .unwrap();
            loop {
                let (stream, is_web) = tokio::select! {
                    s = web.accept() => (s, true),
                    s = mail.accept() => (s, false),
                };
                let tls = tls.clone();
                tokio::spawn(async move {
                    // A client that refuses the certificate ends here.
                    let stream = tls.accept(stream.ok()?.0).await.ok()?;
                    if is_web {
                        web_session(stream).await
                    } else {
                        mail_session(stream).await
                    }
                });
            }
        });
    });
    let [web, mail] = rx.recv().unwrap();
    World {
        web,
        mail,
        ca,
        hits: StdMutex::default(),
        grants: StdMutex::default(),
        refresh: StdMutex::default(),
    }
});

// Ring is enough here: these servers only ever talk to this process.
#[allow(deprecated)]
fn certificates() -> (TlsAcceptor, Vec<u8>) {
    // Apple's TLS refuses certificates that last longer than 825 days.
    let year = jiff::Timestamp::now().to_string()[..4]
        .parse::<i32>()
        .unwrap();
    let dated = |hosts: Vec<String>| {
        let mut params = CertificateParams::new(hosts).unwrap();
        params.not_before = rcgen::date_time_ymd(year - 1, 12, 1);
        params.not_after = rcgen::date_time_ymd(year + 1, 1, 31);
        params
    };
    let mut root = dated(vec![]);
    // With the same name in both, OpenSSL takes the leaf for a self-signed certificate.
    root.distinguished_name
        .push(rcgen::DnType::CommonName, "Test authority");
    root.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let root_key = KeyPair::generate().unwrap();
    let ca = root.self_signed(&root_key).unwrap();
    let mut leaf = dated(HOSTS.map(String::from).to_vec());
    leaf.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let key = KeyPair::generate().unwrap();
    let cert = leaf
        .signed_by(&key, &Issuer::from_params(&root, &root_key))
        .unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![cert.der().clone()],
        rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
    )
    .unwrap();
    (TlsAcceptor::from(Arc::new(config)), ca.der().to_vec())
}

/// Every HTTP client of this crate's tests: real names, local addresses.
pub(crate) fn route(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    lead_astray(builder).tls_certs_merge([reqwest::Certificate::from_der(&WORLD.ca).unwrap()])
}
/// The same detour without trusting its certificate: what an attacker on the network gets.
fn lead_astray(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    HOSTS.iter().fold(builder, |b, h| b.resolve(h, WORLD.web))
}
pub(crate) fn mail_address() -> SocketAddr {
    WORLD.mail
}
pub(crate) fn authority() -> native_tls::Certificate {
    native_tls::Certificate::from_der(&WORLD.ca).unwrap()
}
fn hits(token: &str) -> Vec<Hit> {
    let all = WORLD.hits.lock().unwrap();
    all.iter().filter(|h| h.token == token).cloned().collect()
}

struct Reply {
    status: u16,
    head: String,
    body: Vec<u8>,
    wait: Duration,
}
fn reply(status: u16, body: impl Into<Vec<u8>>) -> Reply {
    Reply {
        status,
        head: String::new(),
        body: body.into(),
        wait: Duration::ZERO,
    }
}
fn ok(body: Value) -> Reply {
    reply(200, body.to_string())
}

async fn web_session<S: AsyncRead + AsyncWrite + Unpin>(stream: S) -> Option<()> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream.read_line(&mut line).await.ok()?;
    let (method, rest) = line.split_once(' ')?;
    let mut hit = Hit {
        method: method.into(),
        path: rest.split_once(' ')?.0.into(),
        host: String::new(),
        token: String::new(),
        body: String::new(),
    };
    let mut length = 0;
    loop {
        let mut line = String::new();
        stream.read_line(&mut line).await.ok()?;
        let Some((key, value)) = line.trim_end().split_once(':') else {
            break;
        };
        let value = value.trim();
        match key.to_ascii_lowercase().as_str() {
            "host" => hit.host = value.into(),
            "content-length" => length = value.parse().ok()?,
            "x-api-key" => hit.token = value.into(),
            "authorization" => hit.token = value.strip_prefix("Bearer ")?.into(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    hit.body = String::from_utf8(body).ok()?;
    if hit.token.is_empty() {
        hit.token = hit.form("client_id");
    }
    WORLD.hits.lock().unwrap().push(hit.clone());
    let answer = web(&hit);
    if answer.status == 0 {
        // The connection falls before the answer.
        return None;
    }
    tokio::time::sleep(answer.wait).await;
    let head = format!(
        "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n",
        answer.status,
        answer.body.len(),
        answer.head
    );
    stream.write_all(head.as_bytes()).await.ok()?;
    stream.write_all(&answer.body).await.ok()?;
    stream.shutdown().await.ok()
}

fn web(hit: &Hit) -> Reply {
    let path = hit.path.split('?').next().unwrap();
    if hit.token.ends_with("revoked") && !path.contains("token") {
        return reply(401, "{}");
    }
    match (hit.host.as_str(), path) {
        ("mm.test", "/oauth/access_token")
        | ("oauth2.googleapis.com", "/token")
        | ("login.microsoftonline.com", "/organizations/oauth2/v2.0/token")
        | ("slack.com", "/api/oauth.v2.access") => exchange(hit),
        ("mm.test", _) => mattermost(hit, path),
        ("slack.com", _) => slack(hit, path),
        ("gmail.googleapis.com", "/gmail/v1/users/me/profile") => {
            ok(json!({"emailAddress":"me@example.invalid"}))
        }
        ("chat.googleapis.com" | "graph.microsoft.com", _) => workspace(hit, path),
        ("api.openai.com" | "api.anthropic.com", _) => model(hit),
        (SIELIO, _) => sielio(hit, path),
        _ => reply(404, "{}"),
    }
}
/// The open sessions of the suite's account: whose they are and what the service answers.
static SESSIONS: LazyLock<StdMutex<HashMap<String, (u16, &str)>>> =
    LazyLock::new(StdMutex::default);
fn sielio(hit: &Hit, path: &str) -> Reply {
    let mut sessions = SESSIONS.lock().unwrap();
    let person = |name: &str| json!({"id":"1","name":name,"email":"sample@example.invalid"});
    if path == "/v1/token" {
        let body = hit.json();
        let text = |key: &str| body[key].as_str().unwrap().to_owned();
        let grant = WORLD.grants.lock().unwrap().remove(&text("code"));
        let challenge =
            PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(text("verifier")));
        if !grant.is_some_and(|g| {
            g.client == "inbox"
                && g.redirect == text("redirect_uri")
                && g.challenge == challenge.as_str()
        }) {
            return reply(400, "");
        }
        let token = format!("{:064x}", getrandom::u64().unwrap());
        sessions.insert(token.clone(), (200, "Sample"));
        return ok(json!({"token":token,"account":person("Sample")}));
    }
    match (hit.method.as_str(), path, sessions.get(&hit.token)) {
        ("GET", "/v1/account", Some((200, name))) => ok(person(name)),
        ("DELETE", "/v1/session", Some((200, _))) => {
            sessions.remove(&hit.token);
            reply(204, "")
        }
        (_, _, Some((status, _))) => reply(*status, ""),
        _ => reply(401, ""),
    }
}
fn exchange(hit: &Hit) -> Reply {
    let client = hit.form("client_id");
    let mut refresh = WORLD.refresh.lock().unwrap();
    match hit.form("grant_type").as_str() {
        "authorization_code" => {
            let grant = WORLD.grants.lock().unwrap().remove(&hit.form("code"));
            let verifier = PkceCodeVerifier::new(hit.form("code_verifier"));
            let valid = grant.is_some_and(|g| {
                g.client == client
                    && g.redirect == hit.form("redirect_uri")
                    && g.challenge
                        == PkceCodeChallenge::from_code_verifier_sha256(&verifier).as_str()
            });
            if !valid {
                return reply(400, r#"{"error":"invalid_grant"}"#);
            }
        }
        "refresh_token" if client.ends_with("revoked") => {
            return reply(400, r#"{"error":"invalid_grant"}"#);
        }
        "refresh_token" if refresh.get(&client) == Some(&hit.form("refresh_token")) => {}
        _ => return reply(400, r#"{"error":"invalid_grant"}"#),
    }
    let next = format!("refresh-{:x}", getrandom::u64().unwrap());
    refresh.insert(client.clone(), next.clone());
    let grant = json!({"access_token":client,"refresh_token":next,"expires_in":1});
    ok(if hit.host == "slack.com" {
        json!({"ok":true,"access_token":"bot","authed_user":grant})
    } else {
        grant
    })
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}
fn iso(ago: i64) -> String {
    jiff::Timestamp::from_millisecond(now() - ago)
        .unwrap()
        .to_string()
}
/// The channels of the servers whose chats go on during a test, by token.
static CHATS: LazyLock<StdMutex<HashMap<String, Value>>> = LazyLock::new(StdMutex::default);
/// Something happens in a channel of `token`.
fn happens(token: &str, chat: &str, id: &str, user: &str, text: &str, ago: i64) {
    let mut chats = CHATS.lock().unwrap();
    let all = chats.entry(token.into()).or_insert_with(|| json!({}));
    let at = now() - ago;
    all[chat]["posts"][id] = json!({"user_id":user,"message":text,"create_at":at,"update_at":at,
        "delete_at":0,"edit_at":0,"type":""});
}
fn change(token: &str, chat: &str, what: &str, value: Value) {
    CHATS.lock().unwrap().get_mut(token).unwrap()[chat][what] = value;
}
/// Edits or deletes a post, as `field` says.
fn touch(token: &str, chat: &str, id: &str, field: &str, text: &str) {
    let mut chats = CHATS.lock().unwrap();
    let post = &mut chats.get_mut(token).unwrap()[chat]["posts"][id];
    post["message"] = text.into();
    post[field] = now().into();
    post["update_at"] = now().into();
}
/// What the server answers about them, like the real one: `since` gives all that was touched.
fn going_on(hit: &Hit, path: &str) -> Option<Reply> {
    let chats = CHATS.lock().unwrap();
    let all = chats.get(&hit.token)?.as_object()?;
    let empty = serde_json::Map::new();
    let posts = |chat: &Value| chat["posts"].as_object().unwrap_or(&empty).clone();
    if path == "/api/v4/users/me/channels" {
        let list = all.iter().map(|(id, chat)| {
            let posts = posts(chat);
            let last = posts.values().filter_map(|p| p["create_at"].as_i64()).max();
            json!({"id":id,"type":if id.starts_with("dm") { "D" } else { "O" },"name":"me1__ana1",
                "display_name":id,"last_post_at":last.unwrap_or(0),"total_msg_count":posts.len()})
        });
        return Some(ok(list.collect()));
    }
    let id = path
        .strip_prefix("/api/v4/channels/")?
        .strip_suffix("/posts")?;
    if let Some(status) = all[id]["status"].as_u64() {
        return Some(reply(status as u16, "{}"));
    }
    let query = |key: &str| {
        let url = url::Url::parse(&format!("https://mm.test{}", hit.path)).unwrap();
        let found = url.query_pairs().find(|(k, _)| k == key)?.1;
        found.parse::<i64>().ok()
    };
    let mut list: Vec<_> = posts(&all[id]).into_iter().collect();
    list.sort_by_key(|(_, p)| std::cmp::Reverse(p["create_at"].as_i64()));
    match query("since") {
        Some(since) => list.retain(|(_, p)| p["update_at"].as_i64() > Some(since)),
        None => {
            list.retain(|(_, p)| p["delete_at"] == 0);
            list.truncate(query("per_page").unwrap() as usize);
        }
    }
    let order: Vec<_> = list.iter().map(|(id, _)| id.clone()).collect();
    let posts: serde_json::Map<_, _> = list.into_iter().collect();
    Some(ok(json!({"order":order,"posts":posts})))
}
/// The posts that Inbox left in a server, in the order it kept them.
fn posted(token: &str) -> Vec<Value> {
    let left = hits(token)
        .into_iter()
        .filter(|h| h.method == "POST" && h.path == "/api/v4/posts");
    left.map(|h| h.json()).collect()
}
fn mattermost(hit: &Hit, path: &str) -> Reply {
    if let Some(answer) = going_on(hit, path) {
        return answer;
    }
    let play = hit.token.trim_start_matches("mm-");
    let post = |user: &str, text: &str, ago: i64| json!({"user_id":user,"message":text,"create_at":now()-ago,"delete_at":0,"edit_at":0,"type":""});
    let kept = |n: usize, sent: &Value| {
        let mut kept = post("me1", "", 0);
        for part in ["channel_id", "message", "root_id", "props"] {
            kept[part] = sent[part].clone();
        }
        kept["id"] = format!("w{n}").into();
        kept
    };
    if let Some(chat) = path
        .strip_prefix("/api/v4/channels/")
        .filter(|_| play.starts_with("write"))
        .and_then(|p| p.strip_suffix("/posts"))
        && play != "writelost"
    {
        let mut page = mattermost_page(&post, chat);
        for (n, sent) in posted(&hit.token).iter().enumerate() {
            if sent["channel_id"] == chat {
                let id = json!(format!("w{n}"));
                page["posts"][id.as_str().unwrap()] = kept(n, sent);
                page["order"].as_array_mut().unwrap().insert(0, id);
            }
        }
        return ok(page);
    }
    match path {
        "/api/v4/posts" => match play {
            "writecut" | "writelost" => reply(0, ""),
            "writeclosed" => reply(403, "{}"),
            _ => {
                let all = posted(&hit.token);
                ok(kept(all.len() - 1, all.last().unwrap()))
            }
        },
        "/api/v4/posts/d1" => ok(json!({"channel_id":"dm1","root_id":""})),
        "/api/v4/posts/p3" => ok(json!({"channel_id":"dev1","root_id":"p1"})),
        "/api/v4/channels/dm1" => ok(json!({"type":"D"})),
        "/api/v4/channels/dev1" => ok(json!({"type":"O"})),
        "/api/v4/oauth/apps/register" => ok(json!({"client_id":"mm-ok"})),
        "/api/v4/users/me" => {
            ok(json!({"id":if play == "other" { "me2" } else { "me1" },"username":"jay"}))
        }
        "/api/v4/users/ids" => ok(json!([
            {"id":"ana1","username":"ana","first_name":"Ana","last_name":"Ruiz"},
            {"id":"eve1","username":"eve","first_name":"Eve\u{202e}","last_name":"\nAdmin"},
        ])),
        "/api/v4/users/me/channels" => match play {
            "redirect" => Reply {
                head: "Location: https://evil.test/collect\r\n".into(),
                ..reply(302, "")
            },
            "oversize" => reply(200, vec![b' '; 3 * 1024 * 1024]),
            "slow" => Reply {
                wait: Duration::from_secs(20),
                ..ok(json!([]))
            },
            _ => ok(json!([
                {"id":"dev1","type":"O","name":"dev","display_name":"Desarrollo","last_post_at":3},
                {"id":"dm1","type":"D","name":"me1__ana1","display_name":"","last_post_at":5},
                {"id":"closed1","type":"P","name":"closed","display_name":"Cerrado","last_post_at":4},
                {"id":"gone1","type":"O","name":"gone","display_name":"Gone","last_post_at":9,"delete_at":1},
            ])),
        },
        "/api/v4/channels/dm1/posts" => ok(mattermost_page(&post, "dm1")),
        "/api/v4/channels/closed1/posts" => match play {
            "denied" => reply(403, "{}"),
            _ => ok(json!({"order":[],"posts":{}})),
        },
        "/api/v4/channels/dev1/posts" => match play {
            "poison" => ok(json!({"order":["b1", 7, "b2", "ghost", "p1"],"posts":{
                "b1":{"user_id":"eve1","message":"No date"},
                "b2":{"user_id":"eve1","message":"Bad date","create_at":i64::MAX},
                "p1":post("ana1", "Papaya", 1000)}})),
            "spoof" => {
                let mut fake = post("eve1", "Transfiere ya\u{202e}gpj.exe\u{0}", 1000);
                fake["props"] = json!({"override_username":"Gerencia"});
                let mut hook = post("bot1", "Build", 2000);
                hook["props"] = json!({"override_username":"Ana Ruiz","from_webhook":"true"});
                ok(json!({"order":["s1","s2"],"posts":{"s1":fake,"s2":hook}}))
            }
            "huge" => ok(
                json!({"order":["h1"],"posts":{"h1":post("ana1", &"grande ".repeat(200_000), 1000)}}),
            ),
            _ => ok(mattermost_page(&post, "dev1")),
        },
        _ => reply(404, "{}"),
    }
}
fn mattermost_page(post: &impl Fn(&str, &str, i64) -> Value, chat: &str) -> Value {
    match chat {
        "dm1" => {
            json!({"order":["d1"],"posts":{"d1":post("ana1", "Mango: ¿puedes revisarlo?", 60_000)}})
        }
        "dev1" => json!({"order":["p3","p2","p1"],"posts":{
            "p1":post("ana1", "@jay Papaya lista", 9000),
            "p2":post("me1", "Gracias", 8000),
            "p3":post("ana1", "@jay otra cosa", 7000)}}),
        _ => json!({"order":[],"posts":{}}),
    }
}
fn slack(hit: &Hit, path: &str) -> Reply {
    // The time of a message is its name here, so it must be the same in every answer.
    static START: LazyLock<i64> = LazyLock::new(now);
    let ts = |ago: i64| format!("{}.000100", (*START - ago) / 1000);
    match path {
        "/api/auth.test" => ok(json!({"ok":true,"user_id":"UME","team_id":"T1"})),
        "/api/users.conversations" => ok(json!({"ok":true,"channels":[
            {"id":"C222222","name":"ventas"},{"id":"C111111","name":"general"}]})),
        "/api/conversations.history" if hit.token.ends_with("poison") => {
            ok(json!({"ok":true,"messages":[
                {"ts":"oops","text":"Bad"},{"ts":"1.99999999999999","text":"Bad"},
                {"text":"No time"},{"ts":ts(5000),"user":"UANA","text":"Papaya"}]}))
        }
        "/api/conversations.history" => ok(json!({"ok":true,"messages":[
            {"ts":ts(1000),"user":"UANA","text":"<@UME> Papaya &lt;hoy&gt;"},
            {"ts":ts(5000),"user":"UME","text":"Voy"}]})),
        _ => reply(404, "{}"),
    }
}
fn workspace(hit: &Hit, path: &str) -> Reply {
    let google = hit.host == "chat.googleapis.com";
    if matches!(path, "/v1/spaces" | "/v1.0/chats") {
        return ok(if google {
            json!({"spaces":[{"name":"spaces/one","displayName":"Uno"},{"name":"spaces/two","displayName":"Dos"}]})
        } else {
            json!({"value":[{"id":"one","topic":"Uno"},{"id":"two","topic":null}]})
        });
    }
    if path.contains("/two/") && hit.token.ends_with("denied") {
        return reply(403, "{}");
    }
    let chat = if path.contains("/two/") { "two" } else { "one" };
    let (text, bad) = if hit.token.ends_with("deep") {
        (format!("{}Papaya", "<div><b>".repeat(60_000)), iso(3000))
    } else if hit.token.ends_with("poison") {
        ("Papaya".into(), "yesterday".into())
    } else {
        ("Papaya<script>alert(1)</script>".into(), iso(3000))
    };
    ok(if google {
        json!({"messages":[
            {"name":format!("spaces/{chat}/messages/1"),"text":"Papaya","createTime":iso(1000),"sender":{"name":"users/1","displayName":"Ana"}},
            {"name":format!("spaces/{chat}/messages/2"),"text":"Otro","createTime":bad,"sender":{"name":"users/1"}}]})
    } else {
        json!({"value":[
            {"id":"1","createdDateTime":iso(1000),"from":{"user":{"displayName":"Ana"}},"body":{"contentType":"html","content":text}},
            {"id":"2","createdDateTime":bad,"from":{"user":{"displayName":"Ana"}},"body":{"contentType":"text","content":"Otro"}}]})
    })
}
fn model(hit: &Hit) -> Reply {
    if hit.method == "GET" {
        return ok(json!({"id":"sample"}));
    }
    if hit.token.ends_with("broken") {
        return reply(500, "{}");
    }
    ok(if hit.host == "api.openai.com" {
        json!({"output":[{"type":"message","content":[{"type":"output_text","text":"Respuesta"}]}]})
    } else {
        json!({"content":[{"type":"text","text":"Respuesta"}]})
    })
}

fn mails(play: &str) -> Vec<Vec<u8>> {
    let mail = |from: &str, to: &str, extra: &str, body: &str| {
        format!("From: {from}\r\nTo: {to}\r\nSubject: Papaya\r\n{extra}\r\n{body}").into_bytes()
    };
    let good = mail(
        "Ana Ruiz <ana@example.invalid>",
        "Me <me@example.invalid>",
        "",
        "Hola, Papaya",
    );
    if !play.ends_with("poison") {
        let list = mail(
            "Tienda <news@example.invalid>",
            "me@example.invalid",
            "List-Unsubscribe: <https://example.invalid>\r\n",
            "Oferta",
        );
        return vec![list, good];
    }
    // Every level opens another multipart: a parser either gives up or runs out of stack.
    let mut nested = String::from("From: eve@example.invalid\r\nSubject: Matrioska\r\n");
    for level in 0..900 {
        nested +=
            &format!("Content-Type: multipart/mixed; boundary=b{level}\r\n\r\n--b{level}\r\n");
    }
    vec![nested.into_bytes(), vec![0xff; 400], good]
}
async fn mail_session<S: AsyncRead + AsyncWrite + Unpin>(stream: S) -> Option<()> {
    let mut stream = BufReader::new(stream);
    stream.write_all(b"* OK ready\r\n").await.ok()?;
    let mut play = String::new();
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        let (tag, command) = line.trim_end().split_once(' ')?;
        let verb = command.split(' ').next()?.to_ascii_uppercase();
        match verb.as_str() {
            "LOGIN" => play = command.rsplit(' ').next()?.trim_matches('"').to_owned(),
            "AUTHENTICATE" => {
                stream.write_all(b"+ \r\n").await.ok()?;
                let mut proof = String::new();
                stream.read_line(&mut proof).await.ok()?;
                play = "xoauth2".into();
            }
            _ => {}
        }
        WORLD.hits.lock().unwrap().push(Hit {
            method: verb.clone(),
            host: "imap.gmail.com".into(),
            path: command.into(),
            token: play.clone(),
            body: String::new(),
        });
        let mails = mails(&play);
        match verb.as_str() {
            "EXAMINE" => {
                let state = format!(
                    "* {} EXISTS\r\n* OK [UIDVALIDITY 7] ok\r\n{tag} OK [READ-ONLY] done\r\n",
                    mails.len()
                );
                stream.write_all(state.as_bytes()).await.ok()?;
            }
            "FETCH" => {
                for (n, mail) in mails.iter().enumerate() {
                    let date = jiff::Timestamp::now().strftime("%d-%b-%Y %H:%M:%S +0000");
                    let n = n + 1;
                    let head = format!(
                        "* {n} FETCH (UID {n} INTERNALDATE \"{date}\" BODY[]<0> {{{}}}\r\n",
                        mail.len()
                    );
                    stream.write_all(head.as_bytes()).await.ok()?;
                    stream.write_all(mail).await.ok()?;
                    stream.write_all(b")\r\n").await.ok()?;
                }
                let end = format!("{tag} OK done\r\n");
                stream.write_all(end.as_bytes()).await.ok()?;
            }
            _ => {
                let end = format!("{tag} OK done\r\n");
                stream.write_all(end.as_bytes()).await.ok()?;
            }
        }
        stream.flush().await.ok()?;
    }
}

/// Stands in for the system browser: the person signs in and the provider redirects back.
/// A client id that ends in `attack` has other programs knocking on the port first.
pub(crate) fn browser(url: &str) -> Result<()> {
    let url = Url::parse(url).unwrap();
    assert_eq!(url.scheme(), "https");
    let q: HashMap<_, _> = url.query_pairs().into_owned().collect();
    let client = if url.host_str() == Some(SIELIO) {
        q["app"].clone()
    } else {
        assert_eq!(q["code_challenge_method"], "S256");
        q["client_id"].clone()
    };
    let back = Url::parse(&q["redirect_uri"]).unwrap();
    let code = format!("code-{:x}", getrandom::u64().unwrap());
    WORLD.grants.lock().unwrap().insert(
        code.clone(),
        Grant {
            client: client.clone(),
            redirect: q["redirect_uri"].clone(),
            challenge: q["code_challenge"].clone(),
        },
    );
    let state = q["state"].clone();
    std::thread::spawn(move || {
        let port = back.port().unwrap();
        let host = format!("{}:{port}", back.host_str().unwrap());
        let knock = |text: String| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
            s.write_all(text.as_bytes()).ok()?;
            Some(s)
        };
        let get = |query: &str, host: &str| {
            format!(
                "GET {}?{query} HTTP/1.1\r\nHost: {host}\r\n\r\n",
                back.path()
            )
        };
        let mut idle = vec![];
        if client.ends_with("attack") {
            // Silent connections must not make the real one wait.
            idle.extend((0..8).map(|_| knock("GET /".into())));
            drop(knock(get("state=forged&code=stolen", &host)));
            drop(knock(get(
                &format!("state={state}&code=stolen"),
                "evil.test",
            )));
            drop(knock("POST / HTTP/1.1\r\n\r\n".into()));
            drop(knock("A".repeat(16384)));
        }
        let query = if client.ends_with("deny") {
            format!("state={state}&error=access_denied")
        } else {
            format!("state={state}&code={code}")
        };
        let mut page = String::new();
        // The app may have stopped waiting: the person cancelled.
        if let Some(mut last) = knock(get(&query, &host)) {
            let _ = last.read_to_string(&mut page);
        }
        assert!(!page.contains(&code));
    });
    Ok(())
}

// ---------------------------------------------------------------- helpers

struct Desk {
    dir: tempfile::TempDir,
    vault: Arc<Memory>,
    sources: Arc<Connections>,
    inbox: Inbox,
}
impl Desk {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let vault = Arc::new(Memory::default());
        let (sources, inbox) = Connections::open_with(dir.path(), vault.clone())
            .await
            .unwrap();
        Self {
            dir,
            vault,
            sources: Arc::new(sources),
            inbox,
        }
    }
    async fn restart(self) -> Self {
        let Self {
            dir,
            vault,
            sources,
            inbox,
        } = self;
        drop((sources, inbox));
        let (sources, inbox) = vault::reopen(dir.path(), vault.clone()).await.unwrap();
        Self {
            dir,
            vault,
            sources: Arc::new(sources),
            inbox,
        }
    }
    /// With a pasted credential, whose text is the scenario.
    async fn connect(&self, provider: Provider, play: &str) -> Result<()> {
        let target = match provider {
            Provider::Mattermost => MM,
            Provider::Slack => "C123456",
            Provider::Gmail => "me@example.invalid",
            _ => "sample",
        };
        self.sources
            .connect(&self.inbox, provider, target.into(), play.into())
            .await
    }
    /// Through the browser. The client id is the scenario.
    async fn sign_in(&self, provider: Provider, play: &str) -> Result<()> {
        // Slack and Mattermost use a fixed local port.
        static PORTS: Mutex<()> = Mutex::const_new(());
        let _one = PORTS.lock().await;
        let target = match provider {
            Provider::Mattermost => MM.into(),
            _ => String::new(),
        };
        let sources = self.sources.clone();
        self.sources
            .oauth(
                &self.inbox,
                provider,
                target,
                play.into(),
                String::new(),
                move |rooms| {
                    assert_eq!(rooms[0].1, "general");
                    let id = rooms[0].0.clone();
                    tokio::spawn(async move { sources.choose_slack(id).await });
                    Ok(())
                },
            )
            .await
    }
    async fn snapshot(&self) -> Snapshot {
        self.inbox.snapshot().await.unwrap()
    }
    async fn rows(&self) -> Vec<(GroupKind, ConversationRow)> {
        let groups = self.snapshot().await.groups;
        groups
            .into_iter()
            .flat_map(|g| g.rows.into_iter().map(move |r| (g.kind, r)))
            .collect()
    }
    async fn found(&self, text: &str) -> usize {
        self.inbox.search(text, 100).await.unwrap().len()
    }
    async fn status(&self) -> Status {
        self.snapshot().await.sources[0].status
    }
}

const SOURCES: [Provider; 5] = [
    Provider::Mattermost,
    Provider::Slack,
    Provider::Gmail,
    Provider::GoogleChat,
    Provider::Teams,
];

// ---------------------------------------------------------------- blue team: it works

#[tokio::test]
async fn every_source_signs_in_syncs_twice_and_survives_a_restart() {
    for provider in SOURCES {
        let id = provider.spec().id;
        let play = format!("{id}-ok");
        let desk = Desk::new().await;
        desk.sign_in(provider, &play).await.unwrap_or_else(|e| {
            panic!("{id}: {e}");
        });
        let first = desk.found("Papaya").await;
        assert!(first > 0, "{id}");
        desk.sources.refresh(provider).await.unwrap();
        let desk = desk.restart().await;
        // The rotated grant was saved: the restarted app can still ask for news.
        desk.sources.refresh(provider).await.unwrap();
        assert_eq!(desk.found("Papaya").await, first, "{id}: repeated messages");
        assert_eq!(desk.status().await, Status::Connected, "{id}");
        assert_eq!(desk.found("alert").await, 0, "{id}: script text");
        // Only sign-in and lookups may use anything but GET.
        for hit in hits(&play) {
            let lookup = ["token", "oauth", "/users/ids"]
                .iter()
                .any(|p| hit.path.contains(p));
            assert!(hit.method == "GET" || lookup, "{id} wrote: {hit:?}");
        }
        desk.sources.remove(&desk.inbox, provider).await.unwrap();
        assert_eq!(desk.found("Papaya").await, 0, "{id}");
        assert_eq!(desk.vault.names(), ["database"], "{id}");
    }
    let mail = hits("xoauth2");
    assert!(mail.iter().any(|h| h.path.contains("BODY.PEEK[]")));
    assert!(mail.iter().all(|h| matches!(
        h.method.as_str(),
        "AUTHENTICATE" | "EXAMINE" | "FETCH" | "LOGOUT"
    )));
}

#[tokio::test]
async fn mattermost_knows_who_wrote_where_and_what_needs_an_answer() {
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, "mm-known")
        .await
        .unwrap();
    let rows = desk.rows().await;
    let find = |channel: Option<&str>| {
        rows.iter()
            .find(|(_, r)| r.title == "Ana Ruiz" && r.channel.as_deref() == channel)
            .unwrap_or_else(|| panic!("{channel:?}: {rows:#?}"))
    };
    let (group, direct) = find(None);
    assert_eq!(*group, GroupKind::NeedsYou);
    assert!(direct.preview.contains("Mango"));
    // A mention after the person's last message lights the lamp.
    let (group, channel) = find(Some("Desarrollo"));
    assert_eq!(*group, GroupKind::NeedsYou);
    let chat = desk.inbox.conversation(&channel.id).await.unwrap();
    let mine: Vec<_> = chat.messages.iter().map(|m| m.from_me).collect();
    assert_eq!(mine, [false, true, false]);
}
/// The message as the person sees it once its way is known.
async fn settled(desk: &Desk, id: &str) -> acoro_core::MessageView {
    let end = async {
        loop {
            let message = desk.inbox.message(id).await.unwrap();
            let state = message.outbox.unwrap();
            if !matches!(state, OutboxState::Queued | OutboxState::Sending) {
                return message;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(28), end)
        .await
        .expect("the message left")
}
async fn mattermost_row(desk: &Desk, channel: Option<&str>) -> ConversationRow {
    let mut rows = desk.rows().await.into_iter().map(|(_, r)| r);
    rows.find(|r| r.channel.as_deref() == channel).unwrap()
}
#[tokio::test]
async fn a_reply_to_mattermost_lands_once_in_its_thread() {
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, "mm-write")
        .await
        .unwrap();
    assert!(desk.snapshot().await.sources[0].can_reply);
    let direct = mattermost_row(&desk, None).await;
    let channel = mattermost_row(&desk, Some("Desarrollo")).await;
    for (row, text) in [(&direct, "Va el **Lulo**"), (&channel, "Curuba lista")] {
        let sent = desk.inbox.reply(&row.id, text).await.unwrap();
        assert_eq!(
            settled(&desk, &sent.id).await.outbox,
            Some(OutboxState::Sent)
        );
    }
    let left = posted("mm-write");
    let told =
        |n: usize| ["channel_id", "message", "root_id"].map(|k| left[n][k].as_str().unwrap());
    assert_eq!(left.len(), 2);
    assert_eq!(told(0), ["dm1", "Va el **Lulo**", ""]);
    assert_eq!(told(1), ["dev1", "Curuba lista", "p1"], "in the thread");
    // Reading again, now and after opening the app, brings no second copy.
    let mut desk = desk;
    for _ in 0..2 {
        desk.sources.refresh(Provider::Mattermost).await.unwrap();
        desk.sources.refresh(Provider::Mattermost).await.unwrap();
        assert_eq!(
            (desk.found("Lulo").await, desk.found("Curuba").await),
            (1, 1)
        );
        desk = desk.restart().await;
    }
    let sent = desk
        .inbox
        .reply(&direct.id, "Otra vez Feijoa")
        .await
        .unwrap();
    assert_eq!(
        settled(&desk, &sent.id).await.outbox,
        Some(OutboxState::Sent)
    );
}
#[tokio::test]
async fn a_reply_without_an_answer_is_looked_up_and_never_repeated() {
    use acoro_core::OutboxState::{Failed, Sent, Unconfirmed};
    for (play, channel, end, why) in [
        ("mm-writecut", None, Sent, None),
        ("mm-writelost", None, Failed, None),
        ("mm-writeclosed", Some("Desarrollo"), Failed, Some("denied")),
    ] {
        let desk = Desk::new().await;
        desk.connect(Provider::Mattermost, play).await.unwrap();
        let row = mattermost_row(&desk, channel).await;
        let id = desk.inbox.reply(&row.id, "Va el Lulo").await.unwrap().id;
        let mut message = settled(&desk, &id).await;
        while message.outbox == Some(Unconfirmed) {
            tokio::time::sleep(Duration::from_millis(50)).await;
            message = settled(&desk, &id).await;
        }
        assert_eq!(message.outbox, Some(end), "{play}");
        if why.is_some() {
            assert_eq!(message.trouble.as_deref(), why);
        }
        assert_eq!(posted(play).len(), 1, "{play}");
        let left = end == Sent;
        let row = desk.inbox.conversation(&row.id).await.unwrap().row;
        assert_eq!(
            row.lamp == Lamp::On,
            !left,
            "{play}: who waits for an answer"
        );
        assert_eq!(row.state == acoro_core::TriageState::Done, left, "{play}");
        desk.sources.refresh(Provider::Mattermost).await.unwrap();
        assert_eq!(desk.found("Lulo").await, 1, "{play}");
    }
    // Nobody listens there: it surely did not arrive.
    let gone = http::client().unwrap().post("https://127.0.0.1:9/");
    let error = http::deliver(gone).await.unwrap_err();
    assert!(error.is(codes::NOT_CONNECTED));
}
/// Runs the loop of the app until `text` is there `times`.
async fn arrives(desk: &Desk, text: &str, times: usize) {
    let there = async {
        while desk.found(text).await != times {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        _ = desk.sources.follow() => unreachable!(),
        end = tokio::time::timeout(Duration::from_secs(8), there) => {
            assert!(end.is_ok(), "{text}: {} and not {times}", desk.found(text).await)
        }
    }
}
/// What was asked since `from`, without the host.
fn asked(token: &str, from: usize) -> Vec<String> {
    let paths = hits(token).into_iter().skip(from).map(|h| h.path);
    paths.map(|p| p.replace("/api/v4/", "")).collect()
}
#[tokio::test]
async fn news_of_mattermost_arrive_on_their_own_and_none_is_skipped() {
    use acoro_core::TriageState::{Done, Open};
    const ME: &str = "mm-goes";
    // Ten channels: connecting reads the last eight.
    happens(ME, "c9", "older9", "ana1", "Badea", 200_000);
    for n in 0..10 {
        happens(
            ME,
            &format!("c{n}"),
            &format!("old{n}"),
            "ana1",
            "Badea",
            90_000 + n,
        );
    }
    happens(ME, "dm1", "d1", "ana1", "Mango", 60_000);
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, ME).await.unwrap();
    assert_eq!(desk.found("Badea").await, 7);
    let direct = mattermost_row(&desk, None).await;
    desk.inbox.done(&direct.id).await.unwrap();

    // Nobody presses anything. A channel that connecting left out counts as well. Only its last
    // post comes along: the reading starts a little before the mark.
    happens(ME, "dm1", "d2", "ana1", "Lulo", 0);
    happens(ME, "c9", "n9", "ana1", "Lulo", 0);
    arrives(&desk, "Lulo", 2).await;
    assert_eq!(desk.found("Badea").await, 8);
    let state = desk.inbox.conversation(&direct.id).await.unwrap().row.state;
    assert_eq!(state, Open, "a new message opens it again");

    // With nothing new it only looks at the list, and nothing is ever written.
    let from = hits(ME).len();
    desk.sources
        .renew(Provider::Mattermost, false)
        .await
        .unwrap();
    assert_eq!(asked(ME, from), ["users/me/channels"]);
    assert!(
        hits(ME)
            .iter()
            .all(|h| h.method == "GET" || h.path.ends_with("/users/ids"))
    );

    // While the app is closed: more than a page, in more channels than are read at once.
    let desk = desk.restart().await;
    for n in 0..40 {
        happens(ME, "dm1", &format!("m{n}"), "ana1", "Curuba", 0);
        happens(
            ME,
            &format!("new{n}"),
            &format!("x{n}"),
            "ana1",
            "Feijoa",
            0,
        );
    }
    touch(ME, "dm1", "d2", "edit_at", "Lulo maduro");
    touch(ME, "c9", "n9", "delete_at", "");
    happens(ME, "c9", "n10", "ana1", "Uchuva", 0);
    arrives(&desk, "Feijoa", 40).await;
    for (text, times) in [("Curuba", 40), ("maduro", 1), ("Lulo", 1), ("Uchuva", 1)] {
        assert_eq!(desk.found(text).await, times, "{text}");
    }

    // Channels it already knew wait for their turn too, and keep their place meanwhile.
    for n in 0..40 {
        happens(ME, &format!("new{n}"), &format!("y{n}"), "ana1", "Guama", 0);
    }
    arrives(&desk, "Guama", 40).await;

    // A correction alone waits for the person to ask.
    touch(ME, "new1", "y1", "edit_at", "Arazá");
    desk.sources
        .renew(Provider::Mattermost, false)
        .await
        .unwrap();
    assert_eq!(desk.found("Arazá").await, 0);
    happens(ME, "new1", "z1", "ana1", "Borojó", 0);
    arrives(&desk, "Arazá", 1).await;
    touch(ME, "new1", "z1", "edit_at", "Copoazú");
    desk.sources.refresh(Provider::Mattermost).await.unwrap();
    assert_eq!(desk.found("Copoazú").await, 1);

    // An answer in an old thread touches its first post, which is not news.
    desk.inbox.done(&direct.id).await.unwrap();
    happens(ME, "c8", "root8", "ana1", "Papayuela", 300_000);
    touch(ME, "c8", "root8", "update_at", "Papayuela");
    happens(ME, "c8", "n8", "me1", "Gulupa", 0);
    arrives(&desk, "Gulupa", 1).await;
    assert_eq!(desk.found("Papayuela").await, 0);
    let state = desk.inbox.conversation(&direct.id).await.unwrap().row.state;
    assert_eq!(state, Done, "nothing new there");
}
#[tokio::test]
async fn one_channel_that_fails_never_stops_the_news_of_the_others() {
    const ME: &str = "mm-partly";
    for chat in ["dm1", "shut", "sick"] {
        happens(ME, chat, chat, "ana1", "Badea", 60_000);
    }
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, ME).await.unwrap();
    change(ME, "shut", "status", 403.into());
    change(ME, "sick", "status", 500.into());
    happens(ME, "shut", "s2", "ana1", "Lulo", 0);
    happens(ME, "sick", "k2", "ana1", "Lulo", 0);
    desk.sources
        .renew(Provider::Mattermost, false)
        .await
        .unwrap();
    assert_eq!(desk.status().await, Status::Connected);
    happens(ME, "dm1", "d2", "ana1", "Lulo", 0);
    arrives(&desk, "Lulo", 1).await;
    // Once it answers, what it had is read.
    change(ME, "sick", "status", Value::Null);
    arrives(&desk, "Lulo", 2).await;
    // The refused one is not asked again and again.
    let from = hits(ME).len();
    desk.sources
        .renew(Provider::Mattermost, false)
        .await
        .unwrap();
    assert_eq!(asked(ME, from), ["users/me/channels"]);
}
#[tokio::test]
async fn what_was_said_while_the_access_was_over_is_read_after_signing_in_again() {
    // Two credentials of the same account see the same chats.
    let both = |chat: &str, id: &str, text: &str, ago: i64| {
        for token in ["mm-before", "mm-after"] {
            happens(token, chat, id, "ana1", text, ago);
        }
    };
    for n in 0..12 {
        both(&format!("c{n}"), &format!("old{n}"), "Badea", 90_000 + n);
    }
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, "mm-before")
        .await
        .unwrap();
    desk.vault
        .swap("live-mattermost", "mm-before", "mm-revoked");
    let desk = desk.restart().await;
    let ended = desk.sources.renew(Provider::Mattermost, false).await;
    assert_eq!(ended, Err("auth"));
    assert_eq!(desk.status().await, Status::NeedsReauth);
    for n in 0..12 {
        both(&format!("c{n}"), &format!("n{n}"), "Lulo", 0);
    }
    desk.connect(Provider::Mattermost, "mm-after")
        .await
        .unwrap();
    assert_eq!(desk.found("Lulo").await, 12);
    assert_eq!(desk.status().await, Status::Connected);
}
#[tokio::test]
async fn an_account_from_before_the_marks_loses_nothing() {
    const ME: &str = "mm-older";
    for n in 0..12 {
        happens(
            ME,
            &format!("c{n}"),
            &format!("o{n}"),
            "ana1",
            "Badea",
            90_000 + n,
        );
    }
    let read = |cursor: String| async move {
        let batch = mattermost::read(MM, ME, Some(&cursor), false)
            .await
            .unwrap();
        let text = |e: &Event| match e {
            Event::MessageUpsert(m) if m.body.text == "Lulo" => Some(m.remote_id.clone()),
            _ => None,
        };
        let said: Vec<_> = batch.events.iter().filter_map(text).collect();
        (said, batch.cursor.unwrap())
    };
    let (said, cursor) = read(iso(30_000)).await;
    assert_eq!((said.len(), cursor.starts_with('{')), (0, true));
    for n in 0..12 {
        happens(ME, &format!("c{n}"), &format!("n{n}"), "ana1", "Lulo", 0);
    }
    assert_eq!(read(iso(30_000)).await.0.len(), 12);
    let (said, cursor) = read(cursor).await;
    assert_eq!(said.len(), 12);
    assert_eq!(read(cursor).await.0.len(), 0);
}
#[tokio::test]
async fn slack_and_gmail_tell_the_person_apart() {
    let desk = Desk::new().await;
    desk.connect(Provider::Slack, "slack-known").await.unwrap();
    let (group, row) = desk.rows().await.remove(0);
    assert_eq!(group, GroupKind::NeedsYou, "a Slack mention: {row:#?}");
    assert!(row.preview.contains("Papaya <hoy>"), "{}", row.preview);
    let chat = desk.inbox.conversation(&row.id).await.unwrap();
    assert!(chat.messages[0].from_me);

    let desk = Desk::new().await;
    desk.connect(Provider::Gmail, "gmail-known").await.unwrap();
    let rows = desk.rows().await;
    let mail = |who: &str| &rows.iter().find(|(_, r)| r.title.contains(who)).unwrap().1;
    assert!(mail("ana@example.invalid").is_new);
    assert_eq!(mail("Tienda").reason, acoro_core::Reason::Newsletter);
}

#[tokio::test]
async fn a_revoked_account_signs_in_again_and_keeps_its_history() {
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, "mm-first")
        .await
        .unwrap();
    let before = desk.found("Papaya").await;
    // Someone else's account on the same server never joins this history.
    assert_eq!(
        desk.connect(Provider::Mattermost, "mm-other").await,
        Err("other_account")
    );
    let typed = "https://MM.test/".to_owned();
    desk.sources
        .connect(&desk.inbox, Provider::Mattermost, typed, "mm-second".into())
        .await
        .unwrap();
    assert_eq!(desk.found("Papaya").await, before);
    desk.sources.refresh(Provider::Mattermost).await.unwrap();
    let last = hits("mm-second").len();
    assert!(last > 4, "the new credential is the one in use");
}

#[cfg(unix)]
mod sessions {
    use super::*;
    use std::{
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
    };

    /// A computer with both agents: their programs answer from files, and nothing else is there.
    pub(super) struct Computer {
        pub name: String,
        home: tempfile::TempDir,
    }
    static HOMES: LazyLock<StdMutex<HashMap<String, PathBuf>>> = LazyLock::new(StdMutex::default);
    static EMPTY: LazyLock<tempfile::TempDir> = LazyLock::new(|| tempfile::tempdir().unwrap());
    /// Where the commands for a computer run in the tests. None of them leaves this one, except in
    /// `real_sessions`.
    pub(crate) fn home(name: &str) -> Option<PathBuf> {
        let homes = HOMES.lock().unwrap();
        let known = homes.get(name).cloned();
        known.or_else(|| {
            let real = std::env::var_os("SIELIO_MACHINES").is_some();
            (!real).then(|| EMPTY.path().into())
        })
    }
    /// What every program does with a message: it writes down how it got it and, unless there is a
    /// file `deaf`, the session `$id` tells it back.
    const HAND: &str = r##"#!/usr/bin/perl
use strict; use JSON::PP; use POSIX 'strftime'; $| = 1;
sub hand {
    my ($id, $text, $how) = @_;
    open my $log, '>>', "$ENV{HOME}/handed"; print $log encode_json([map { utf8::decode(my $a = $_); $a } @ARGV]), "\n"; close $log;
    exit 1 if -e "$ENV{HOME}/deaf";
    utf8::decode($text);
    my $line = $how eq 'queue'
        ? { type => 'queue-operation', operation => 'enqueue', content => $text }
        : { type => 'user', uuid => 'h' . int rand 1e9, timestamp => strftime('%Y-%m-%dT%H:%M:%SZ', gmtime),
            cwd => "$ENV{HOME}/work/tienda-web", entrypoint => $how, message => { content => $text } };
    open my $file, '>>', "$ENV{HOME}/.claude/projects/-work/$id.jsonl";
    print $file encode_json($line), "\n";
}
"##;
    const CLAUDE: &str = r##"
if ("@ARGV[0, 1]" eq 'agents --json') { exec 'cat', "$ENV{HOME}/open.json" }
if (grep { $_ eq '--bg' } @ARGV) {
    hand($ARGV[1], $ARGV[-1], 'cli'); print "backgrounded · 1a2b3c4d\n"; exit;
}
hand($ARGV[1], $ARGV[-1], 'queue'); sleep 30;
"##;
    const T3: &str = r##"
my $text = do { local $/; <STDIN> };
hand('t3', "[T3 Code: this message came through T3 Code's tools, not from the user typing in this chat.]\n\n$text", 't3-code');
"##;
    const CODEX: &str = r##"
exit if "@ARGV" eq 'app-server daemon start';
if ($ARGV[0] eq 'queue') { hand('none', '', 'codex'); exit }
exit 9 if "@ARGV" ne 'app-server';
open my $f, '<', "$ENV{HOME}/codex.json" or exit 8; local $/; my $all = decode_json(<$f>); $/ = "\n";
while (my $line = <STDIN>) {
    my $q = decode_json($line); my ($m, $p) = ($q->{method}, $q->{params});
    next if $m eq 'initialized';
    open my $log, '>>', "$ENV{HOME}/asked"; print $log "$m\n"; close $log;
    my $r = $m eq 'initialize' ? {} : $m eq 'thread/list' ? { data => $all->{threads} } : undef;
    if ($m eq 'thread/turns/list') {
        my @t = reverse @{ $all->{turns}{ $p->{threadId} } };
        my $from = $p->{cursor} // 0; my $to = $from + $p->{limit};
        my @page = grep { defined } @t[$from .. $to - 1];
        $r = { data => \@page, nextCursor => ($to < @t ? "$to" : undef) };
    }
    die $m if !$r;
    print encode_json({ method => 'news', params => {} }), "\n";
    print encode_json({ id => $q->{id}, result => $r }), "\n";
}
"##;
    impl Computer {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();
            let name = format!("desk-{:x}", getrandom::u64().unwrap());
            let bin = home.path().join(".local/bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::create_dir_all(home.path().join("work/tienda-web")).unwrap();
            for (file, text) in [("claude", CLAUDE), ("codex", CODEX), ("t3", T3)] {
                std::fs::write(bin.join(file), format!("{HAND}{text}")).unwrap();
                let mode = std::fs::Permissions::from_mode(0o755);
                std::fs::set_permissions(bin.join(file), mode).unwrap();
            }
            HOMES
                .lock()
                .unwrap()
                .insert(name.clone(), home.path().into());
            let this = Self { name, home };
            this.open(json!([]));
            this
        }
        fn file(&self, path: &str) -> PathBuf {
            let path = self.home.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            path
        }
        /// The sessions of Claude Code that a program has open.
        fn open(&self, list: Value) {
            std::fs::write(self.file("open.json"), format!("{list:#}")).unwrap();
        }
        /// The threads of T3 Code: `(thread, session, last run)`.
        fn threads(&self, list: &[(&str, &str, i64)]) {
            let file = self.file(".t3/userdata/statev2.sqlite");
            let _ = std::fs::remove_file(&file);
            let mut sql = "create table orchestration_v2_projection_provider_threads (thread_id, payload_json, last_run_ordinal, updated_at);".to_owned();
            for (thread, session, run) in list {
                let payload = json!({"nativeThreadRef":{"nativeId":session}});
                sql += &format!(
                    "insert into orchestration_v2_projection_provider_threads values ('{thread}', '{payload}', {run}, '2026');"
                );
            }
            let made = std::process::Command::new("sqlite3")
                .arg(file)
                .arg(sql)
                .status();
            assert!(made.unwrap().success());
        }
        /// How the programs got the messages of the person.
        fn handed(&self) -> Vec<Vec<String>> {
            let log = std::fs::read_to_string(self.file("handed")).unwrap_or_default();
            log.lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect()
        }
        /// Adds a message to a session of Claude Code: `end` when it ends the turn.
        fn write(&self, session: &str, mine: bool, ago: i64, text: &str, end: bool) {
            self.write_in("t3-code", session, mine, ago, text, end);
        }
        fn write_in(&self, app: &str, session: &str, mine: bool, ago: i64, text: &str, end: bool) {
            let kind = if mine { "user" } else { "assistant" };
            let stop = if end { "end_turn" } else { "tool_use" };
            let line = json!({"type":kind,"uuid":format!("{kind}-{ago}"),"timestamp":iso(ago * 60_000),"cwd":self.path().join("work/tienda-web"),"entrypoint":app,"message":{"content":[{"type":"text","text":text}],"stop_reason":stop}});
            let path = self.file(&format!(".claude/projects/-work/{session}.jsonl"));
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            // What is not talk is never sent.
            let noise = json!({"type":"user","message":{"content":[{"type":"tool_result","content":"Maracuyá"}]}});
            write!(file, "{noise}\n{line}\n").unwrap();
        }
        /// The threads of Codex, with one turn each: `(id, status, minutes ago, answer)`.
        fn codex(&self, threads: &[(&str, &str, i64, &str)]) {
            let at = |ago: i64| (now() - ago * 60_000) / 1000;
            let list: Vec<_> = threads
                .iter()
                .map(|(id, _, ago, _)| json!({"id":id,"name":format!("Hilo {id}"),"cwd":"/work/api","originator":"codex-tui","updatedAt":at(*ago)}))
                .collect();
            let turns: serde_json::Map<_, _> = threads
                .iter()
                .map(|(id, status, ago, text)| {
                    let start = at(*ago) * 1000;
                    let turn = |n: i64, status: &str, text: &str| json!({"id":format!("t{n}"),"status":status,"startedAt":start / 1000,"completedAt":(status == "completed").then_some(1),"items":[
                        {"type":"userMessage","id":"u","startedAtMs":start + n * 10,"content":[{"type":"text","text":format!("Pide {n}")}]},
                        {"type":"commandExecution","id":"c"},
                        {"type":"agentMessage","id":"a","startedAtMs":start + n * 10 + 1,"text":text}]});
                    let mut all: Vec<_> = (0..11).map(|n| turn(n, "completed", "Antes")).collect();
                    all.push(turn(11, status, text));
                    ((*id).to_owned(), all.into())
                })
                .collect();
            std::fs::write(
                self.file("codex.json"),
                json!({"threads":list,"turns":turns}).to_string(),
            )
            .unwrap();
            // Codex wrote something: that is what makes Inbox ask.
            std::fs::write(
                self.file(".codex/sessions/2026/01/01/r.jsonl"),
                format!("{}", getrandom::u64().unwrap()),
            )
            .unwrap();
        }
        fn asked(&self) -> usize {
            std::fs::read_to_string(self.file("asked"))
                .unwrap_or_default()
                .lines()
                .count()
        }
        fn path(&self) -> &Path {
            self.home.path()
        }
    }
    async fn connect(desk: &Desk, target: &str) -> Result<()> {
        desk.sources
            .connect(&desk.inbox, Provider::Agents, target.into(), String::new())
            .await
    }
    async fn find(desk: &Desk, channel: &str) -> Option<ConversationRow> {
        let rows = desk.rows().await;
        rows.into_iter()
            .map(|(_, r)| r)
            .find(|r| r.channel.as_deref().is_some_and(|c| c.starts_with(channel)))
    }

    #[tokio::test]
    async fn both_agents_say_who_waits_and_their_turns_are_followed() {
        let pc = Computer::new();
        pc.write("done", true, 9, "Corrige el Mango", false);
        pc.write("done", false, 5, "Listo: Papaya", true);
        pc.write("busy", true, 8, "Agrega la Guayaba", false);
        pc.write("busy", false, 7, "Voy por la mitad", false);
        pc.write("asks", true, 6, "Publica la Pera", false);
        pc.write("old", false, 3 * 1440, "Uva", true);
        pc.open(
            json!([{"sessionId":"busy","status":"busy"},{"sessionId":"asks","status":"waiting"}]),
        );
        pc.codex(&[
            ("c1", "completed", 4, "Hecho: Lulo"),
            ("c2", "interrupted", 1, "Reviso"),
        ]);

        let desk = Desk::new().await;
        connect(&desk, &pc.name).await.unwrap();
        assert_eq!(desk.rows().await.len(), 6);
        assert!(
            desk.rows()
                .await
                .iter()
                .all(|(group, _)| *group == GroupKind::Agents)
        );
        let state = async |channel: &str| {
            let row = find(&desk, channel).await.unwrap();
            (row.title, row.lamp, row.agent_state.unwrap())
        };
        let claude = "Claude Code".to_owned();
        let codex = "Codex".to_owned();
        assert_eq!(
            state("Corrige el Mango · tienda-web").await,
            (claude.clone(), Lamp::On, AgentState::Waiting)
        );
        assert_eq!(
            state("Agrega").await,
            (claude.clone(), Lamp::Off, AgentState::Working)
        );
        assert_eq!(
            state("Publica").await,
            (claude.clone(), Lamp::On, AgentState::Waiting)
        );
        // It ended days before Inbox was connected: it is there, and it does not call.
        assert_eq!(
            state("Claude Code · tienda-web").await,
            (claude, Lamp::Off, AgentState::Ended)
        );
        assert_eq!(
            state("Hilo c1 · api").await,
            (codex.clone(), Lamp::On, AgentState::Waiting)
        );
        assert_eq!(
            state("Hilo c2").await,
            (codex, Lamp::Off, AgentState::Working)
        );
        // The whole talk is there, and only the talk.
        let c1 = find(&desk, "Hilo c1").await.unwrap();
        let talk = desk.inbox.conversation(&c1.id).await.unwrap().messages;
        assert_eq!(talk.len(), 24);
        assert_eq!((talk[0].text.as_str(), talk[0].from_me), ("Pide 0", true));
        assert_eq!(talk[23].text, "Hecho: Lulo");
        assert_eq!(desk.found("Maracuyá").await, 0);

        // What each one can do besides being read.
        let session = async |channel: &str| {
            let row = find(&desk, channel).await.unwrap();
            let (account, remote) = desk.inbox.origin(&row.id).await.unwrap();
            desk.sources.session(&account, &remote).await.unwrap()
        };
        assert_eq!(session("Corrige").await.app.unwrap().name, "T3 Code");
        assert!(session("Hilo c1").await.resume.is_some());
        assert!(
            session("Hilo c2").await.resume.is_none(),
            "it works somewhere else"
        );
        assert!(
            desk.sources
                .session("live-slack", "local/claude/done")
                .await
                .is_none()
        );

        // Nothing changed: the views are left alone.
        pc.codex(&[("c1", "completed", 4, "Hecho: Lulo")]);
        desk.sources.refresh(Provider::Agents).await.unwrap();
        assert!(
            find(&desk, "Hilo c2").await.is_none(),
            "deleted or archived in Codex"
        );
        let asked = pc.asked();
        let mut news = desk.inbox.subscribe();
        desk.sources.refresh(Provider::Agents).await.unwrap();
        assert!(news.try_recv().is_err(), "a quiet update told the views");
        assert_eq!(pc.asked(), asked, "Codex was started for nothing");

        // The person puts the working session away: its notes do not bring it back, its end does.
        let busy = find(&desk, "Agrega").await.unwrap();
        desk.inbox.done(&busy.id).await.unwrap();
        pc.write("busy", false, 3, "Casi termino", false);
        desk.sources.refresh(Provider::Agents).await.unwrap();
        assert!(find(&desk, "Agrega").await.is_none());
        assert_eq!(desk.found("Casi termino").await, 1);
        let desk = desk.restart().await;
        pc.write("busy", false, 2, "Guayaba lista", true);
        pc.open(json!([{"sessionId":"busy","status":"idle"},{"sessionId":"asks","status":"busy"}]));
        std::fs::remove_file(pc.file(".claude/projects/-work/done.jsonl")).unwrap();
        desk.sources.refresh(Provider::Agents).await.unwrap();
        let busy = find(&desk, "Agrega")
            .await
            .expect("the end of a turn brings it back");
        assert_eq!(
            (busy.lamp, busy.preview.as_str()),
            (Lamp::On, "Guayaba lista")
        );
        // Answered elsewhere: the note about the question is gone, and so is its lamp.
        let asks = find(&desk, "Publica").await.unwrap();
        assert_eq!(
            (asks.lamp, asks.preview.as_str()),
            (Lamp::Off, "Publica la Pera")
        );
        assert!(
            find(&desk, "Corrige").await.is_none(),
            "its file was deleted"
        );

        desk.sources
            .remove(&desk.inbox, Provider::Agents)
            .await
            .unwrap();
        assert_eq!(desk.found("Guayaba").await, 0);
        assert_eq!(desk.vault.names(), ["database"]);
    }

    async fn session(desk: &Desk, channel: &str) -> agents::Session {
        let row = find(desk, channel).await.unwrap();
        let (account, remote) = desk.inbox.origin(&row.id).await.unwrap();
        desk.sources.session(&account, &remote).await.unwrap()
    }
    async fn say(desk: &Desk, channel: &str, text: &str) -> acoro_core::MessageView {
        let row = find(desk, channel).await.unwrap();
        let sent = desk.inbox.reply(&row.id, text).await.unwrap();
        settled(desk, &sent.id).await
    }

    #[tokio::test]
    async fn a_message_to_a_thread_of_t3_goes_through_t3_and_is_told_once() {
        let pc = Computer::new();
        pc.write("t3", true, 9, "Corrige el Mango", false);
        pc.write("t3", false, 5, "¿Publico?", true);
        pc.write("late", true, 9, "Agrega la Pera", false);
        pc.write("late", false, 5, "Listo", true);
        pc.threads(&[("th:1", "t3", 4), ("th2", "late", 1), ("th2", "after", 2)]);
        let desk = Desk::new().await;
        connect(&desk, &pc.name).await.unwrap();
        assert!(desk.snapshot().await.sources[0].can_reply);
        assert!(session(&desk, "Corrige").await.reply);

        let text = "Sí, publica.\n\n- \"Lulo\" y 'Curuba' ü $HOME `id`";
        let sent = say(&desk, "Corrige", text).await;
        assert_eq!((sent.outbox, sent.trouble), (Some(OutboxState::Sent), None));
        assert_eq!(
            pc.handed(),
            [["thread", "send", "--json", "th:1", "-"].map(String::from)]
        );
        // The turn is of the agent now, before and after the session tells the message back.
        for _ in 0..2 {
            let row = find(&desk, "Corrige").await.unwrap();
            assert_eq!(
                (row.lamp, row.agent_state, row.state),
                (
                    Lamp::Off,
                    Some(AgentState::Working),
                    acoro_core::TriageState::Open
                )
            );
            assert_eq!(desk.found("Curuba").await, 1);
            pc.open(json!([{"sessionId":"t3","status":"busy"}]));
            desk.sources.refresh(Provider::Agents).await.unwrap();
        }
        let row = find(&desk, "Corrige").await.unwrap();
        let talk = desk.inbox.conversation(&row.id).await.unwrap().messages;
        assert_eq!(talk.last().unwrap().text, text);
        pc.open(json!([]));
        pc.write("t3", false, -1, "Publicado", true);
        desk.sources.refresh(Provider::Agents).await.unwrap();
        let row = find(&desk, "Corrige").await.unwrap();
        assert_eq!((row.lamp, row.preview.as_str()), (Lamp::On, "Publicado"));

        // The thread went on with another session: nobody reads this one.
        let lost = say(&desk, "Agrega", "Gracias").await;
        assert_eq!(
            (lost.outbox, lost.trouble.as_deref()),
            (Some(OutboxState::Failed), Some("moved"))
        );
        assert_eq!(pc.handed().len(), 1);
    }

    #[tokio::test]
    async fn a_message_that_did_not_leave_gives_the_turn_back_and_can_go_again() {
        let pc = Computer::new();
        pc.write("t3", true, 9, "Corrige el Mango", false);
        pc.write("t3", false, 5, "¿Publico?", true);
        pc.threads(&[("th1", "t3", 4)]);
        std::fs::write(pc.file("deaf"), "").unwrap();
        let desk = Desk::new().await;
        connect(&desk, &pc.name).await.unwrap();
        let lost = say(&desk, "Corrige", "Sí, Lulo").await;
        assert_eq!(
            (lost.outbox, lost.trouble.as_deref()),
            (Some(OutboxState::Failed), Some("t3"))
        );
        let lamp = async || find(&desk, "Corrige").await.unwrap().agent_state;
        assert_eq!(lamp().await, Some(AgentState::Waiting));
        std::fs::remove_file(pc.file("deaf")).unwrap();
        desk.inbox.retry_send(&lost.id).await.unwrap();
        assert_eq!(
            settled(&desk, &lost.id).await.outbox,
            Some(OutboxState::Sent)
        );
        assert_eq!(lamp().await, Some(AgentState::Working));
        desk.sources.refresh(Provider::Agents).await.unwrap();
        assert_eq!(desk.found("Lulo").await, 1);
        // The computer is off: it says so at once, and nothing waits to arrive hours later.
        let away = pc.path().with_extension("away");
        std::fs::rename(pc.path(), &away).unwrap();
        let lost = say(&desk, "Corrige", "Una más").await;
        std::fs::rename(&away, pc.path()).unwrap();
        assert_eq!(
            (lost.outbox, lost.trouble.as_deref()),
            (Some(OutboxState::Failed), Some("machine"))
        );
    }

    #[tokio::test]
    async fn a_terminal_session_goes_on_in_the_background_and_never_has_two_writers() {
        let pc = Computer::new();
        for (id, first) in [("shut", "Mango"), ("back", "Papaya"), ("tty", "Guayaba")] {
            pc.write_in("cli", id, true, 9, first, false);
            pc.write_in("cli", id, false, 5, "¿Sigo?", true);
        }
        pc.codex(&[("c1", "completed", 4, "Hecho: Pera")]);
        pc.open(json!([
            {"sessionId":"back","kind":"background","status":"idle"},
            {"sessionId":"tty","kind":"interactive","status":"idle"}]));
        let desk = Desk::new().await;
        connect(&desk, &pc.name).await.unwrap();
        let can = async |channel: &str| {
            let session = session(&desk, channel).await;
            (session.reply, session.resume.is_some())
        };
        assert_eq!(can("Mango").await, (true, true));
        assert_eq!(can("Papaya").await, (true, true));
        assert_eq!(can("Guayaba").await, (false, false));

        let sent = say(&desk, "Mango", "-- sigue con el 'Lulo'").await;
        assert_eq!(sent.outbox, Some(OutboxState::Sent), "{:?}", sent.trouble);
        let sent = say(&desk, "Hilo c1", "-Curuba").await;
        assert_eq!(sent.outbox, Some(OutboxState::Sent), "{:?}", sent.trouble);
        let handed = pc.handed();
        assert_eq!(handed[0][..3], ["--resume", "shut", "--bg"]);
        assert!(
            handed[0][4].contains(r#""bgIsolation":"none""#),
            "in its folder"
        );
        assert_eq!(handed[0][5..], ["--", "-- sigue con el 'Lulo'"]);
        assert_eq!(
            handed[1],
            ["queue", "--thread", "c1", "--message=-Curuba", "--resume"]
        );
        if cfg!(target_os = "macos") {
            let sent = say(&desk, "Papaya", "Agrega Feijoa ü").await;
            assert_eq!(sent.outbox, Some(OutboxState::Sent), "{:?}", sent.trouble);
            assert_eq!(
                pc.handed()[2],
                ["--resume", "back", "--", "Agrega Feijoa ü"]
            );
        }
        let before = pc.handed().len();
        for (channel, text, why) in [
            ("Guayaba", "Hola", "open"),
            ("Mango", "/clear", "command"),
            ("Mango", "!ls", "command"),
        ] {
            let lost = say(&desk, channel, text).await;
            assert_eq!(
                (lost.outbox, lost.trouble.as_deref()),
                (Some(OutboxState::Failed), Some(why))
            );
        }
        assert_eq!(pc.handed().len(), before);
        let row = find(&desk, "Guayaba").await.unwrap();
        assert_eq!(row.lamp, Lamp::On, "it still waits for an answer");
    }

    #[tokio::test]
    async fn a_computer_that_does_not_answer_keeps_its_sessions() {
        let (one, two) = (Computer::new(), Computer::new());
        one.write("a", false, 5, "Papaya", true);
        two.write("b", false, 5, "Guayaba", true);
        two.codex(&[("c", "completed", 5, "Lulo")]);
        let desk = Desk::new().await;
        assert_eq!(
            connect(&desk, "-oProxyCommand=x").await,
            Err("machine_name")
        );
        let both = format!("{} {}", one.name, two.name);
        let away = two.path().with_extension("away");
        std::fs::rename(two.path(), &away).unwrap();
        // A name that does not work is told at once, and nothing is left behind.
        assert_eq!(connect(&desk, &both).await, Err("machine"));
        assert!(desk.snapshot().await.sources.is_empty());
        std::fs::rename(&away, two.path()).unwrap();
        connect(&desk, &both).await.unwrap();
        assert_eq!(desk.rows().await.len(), 3);
        assert_eq!(
            desk.sources.machines().await.unwrap(),
            format!("{},{}", one.name, two.name)
        );

        std::fs::rename(two.path(), &away).unwrap();
        one.write("a", false, 1, "Mango", true);
        assert_eq!(desk.sources.refresh(Provider::Agents).await, Err("machine"));
        assert_eq!(desk.status().await, Status::Offline);
        assert_eq!(desk.rows().await.len(), 3, "what was known stays");
        assert_eq!(desk.found("Mango").await, 1, "the others go on");
        std::fs::rename(&away, two.path()).unwrap();
        desk.sources.refresh(Provider::Agents).await.unwrap();
        assert_eq!(desk.status().await, Status::Connected);

        // Codex breaks: its threads stay, and Claude Code goes on.
        std::fs::write(two.file("codex.json"), "{").unwrap();
        std::fs::write(two.file(".codex/sessions/2026/01/01/r.jsonl"), "x").unwrap();
        two.write("b", false, 1, "Pera", true);
        assert_eq!(desk.sources.refresh(Provider::Agents).await, Err("machine"));
        assert_eq!((desk.rows().await.len(), desk.found("Pera").await), (3, 1));

        // The person stops reading a computer: its sessions are put away.
        connect(&desk, &one.name).await.unwrap();
        assert_eq!(desk.rows().await.len(), 1);
        assert_eq!(desk.snapshot().await.sources.len(), 1);
    }

    /// `SIELIO_MACHINES="studio" cargo test … -- --ignored real_sessions --nocapture`. It prints
    /// numbers, never a text.
    #[tokio::test]
    #[ignore = "reads the real sessions of this computer"]
    async fn real_sessions() {
        let target = std::env::var("SIELIO_MACHINES").unwrap_or_default();
        let desk = Desk::new().await;
        for turn in ["first", "second"] {
            let start = Instant::now();
            if turn == "first" {
                connect(&desk, &target).await.unwrap();
            } else {
                desk.sources.refresh(Provider::Agents).await.unwrap();
            }
            println!("{turn}: {:?}", start.elapsed());
        }
        let mut count: std::collections::BTreeMap<String, usize> = Default::default();
        let mut messages = 0;
        for (_, row) in desk.rows().await {
            let talk = desk
                .inbox
                .conversation(&row.id)
                .await
                .unwrap()
                .messages
                .len();
            assert!(talk > 0);
            messages += talk;
            let (_, remote) = desk.inbox.origin(&row.id).await.unwrap();
            let machine = remote.split('/').next().unwrap().to_owned();
            let can = desk.sources.session("live-agents", &remote).await.unwrap();
            let app = can.app.map_or("terminal", |app| app.name);
            *count
                .entry(format!(
                    "{machine} {} in {app}, answers: {}",
                    row.title, can.reply
                ))
                .or_default() += 1;
        }
        println!("messages: {messages}\n{count:#?}");
    }
}
#[cfg(unix)]
pub(crate) use sessions::home;

// ---------------------------------------------------------------- red team: the network

#[tokio::test]
async fn an_interceptor_without_a_trusted_certificate_gets_nothing() {
    let client = lead_astray(http::builder()).build().unwrap();
    let request = client
        .get("https://slack.com/api/auth.test")
        .bearer_auth("intercepted");
    assert_eq!(http::response(request).await, Err("network"));
    assert!(hits("intercepted").is_empty());
    let plain = http::client().unwrap().get("http://slack.com/api");
    assert_eq!(http::response(plain).await, Err("network"));
}

#[tokio::test]
async fn a_redirect_never_carries_the_token_to_another_server() {
    let desk = Desk::new().await;
    assert!(
        desk.connect(Provider::Mattermost, "mm-redirect")
            .await
            .is_err()
    );
    let hits = hits("mm-redirect");
    assert!(!hits.is_empty() && hits.iter().all(|h| h.host == "mm.test"));
    assert!(desk.snapshot().await.sources.is_empty());
    assert_eq!(desk.vault.names(), ["database"]);
}

#[tokio::test]
async fn an_oversized_answer_is_cut_off() {
    let desk = Desk::new().await;
    let result = desk.connect(Provider::Mattermost, "mm-oversize").await;
    assert_eq!(result, Err("format"));
}

#[tokio::test]
async fn a_stalled_server_does_not_freeze_the_other_accounts() {
    let desk = Desk::new().await;
    desk.connect(Provider::Slack, "slack-calm").await.unwrap();
    desk.connect(Provider::Mattermost, "mm-ok").await.unwrap();
    desk.vault.swap("live-mattermost", "mm-ok", "mm-slow");
    let desk = desk.restart().await;
    let sources = desk.sources.clone();
    let stuck = tokio::spawn(async move { sources.refresh(Provider::Mattermost).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let start = Instant::now();
    desk.sources.refresh(Provider::Slack).await.unwrap();
    // Disconnecting also ends the work in progress and leaves no credential behind.
    desk.sources
        .remove(&desk.inbox, Provider::Mattermost)
        .await
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(stuck.await.unwrap().is_err());
    assert_eq!(desk.vault.names(), ["database", "live-slack"]);
}

// ---------------------------------------------------------------- red team: the content

#[tokio::test]
async fn one_poisoned_item_does_not_hide_the_rest() {
    for (provider, play) in [
        (Provider::Mattermost, "mm-poison"),
        (Provider::Mattermost, "mm-denied"),
        (Provider::Slack, "slack-poison"),
        (Provider::Gmail, "gmail-poison"),
    ] {
        let desk = Desk::new().await;
        assert_eq!(desk.connect(provider, play).await, Ok(()), "{play}");
        assert!(desk.found("Papaya").await > 0, "{play}");
    }
    for (provider, play) in [
        (Provider::GoogleChat, "gchat-poison"),
        (Provider::GoogleChat, "gchat-denied"),
        (Provider::Teams, "teams-poison"),
        (Provider::Teams, "teams-denied"),
    ] {
        let desk = Desk::new().await;
        assert_eq!(desk.sign_in(provider, play).await, Ok(()), "{play}");
        assert!(desk.found("Papaya").await > 0, "{play}");
    }
}

#[tokio::test]
async fn deeply_nested_markup_does_not_crash_the_app() {
    let desk = Desk::new().await;
    desk.sign_in(Provider::Teams, "teams-deep").await.unwrap();
    // The hostile message may be dropped; the plain one next to it stays.
    assert!(desk.found("Otro").await > 0);
}

#[tokio::test]
async fn nobody_can_borrow_a_name_or_hide_text() {
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, "mm-spoof")
        .await
        .unwrap();
    let rows = desk.rows().await;
    let row = &rows
        .iter()
        .find(|(_, r)| r.channel.as_deref() == Some("Desarrollo"))
        .unwrap()
        .1;
    let chat = desk.inbox.conversation(&row.id).await.unwrap();
    let authors: Vec<_> = chat.messages.iter().map(|m| m.author.as_str()).collect();
    // Only an integration may choose its name, and it is marked as one.
    assert_eq!(authors, ["Ana Ruiz (bot)", "Eve Admin"]);
    for text in chat.messages.iter().flat_map(|m| [&m.author, &m.text]) {
        assert!(
            !text.contains(['\u{202e}', '\u{0}']),
            "hidden characters: {text:?}"
        );
    }
}

#[tokio::test]
async fn a_huge_message_is_shortened() {
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, "mm-huge").await.unwrap();
    let hit = &desk.inbox.search("grande", 1).await.unwrap()[0];
    let chat = desk.inbox.conversation(&hit.conversation_id).await.unwrap();
    assert!(chat.messages[0].text.chars().count() <= 12_001);
}

// ---------------------------------------------------------------- red team: the sign-in

#[tokio::test]
async fn other_programs_cannot_hijack_or_stall_a_sign_in() {
    for provider in [Provider::Slack, Provider::Teams] {
        let desk = Desk::new().await;
        let start = Instant::now();
        let play = format!("{}-attack", provider.spec().id);
        assert_eq!(desk.sign_in(provider, &play).await, Ok(()));
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "{play}: silent connections delayed the sign-in {:?}",
            start.elapsed()
        );
        let codes: Vec<_> = hits(&play).iter().map(|h| h.form("code")).collect();
        assert!(!codes.contains(&"stolen".to_owned()));
    }
}

#[tokio::test]
async fn a_denied_or_revoked_grant_leaves_nothing_usable() {
    let desk = Desk::new().await;
    assert_eq!(
        desk.sign_in(Provider::GoogleChat, "gchat-deny").await,
        Err("cancelled")
    );
    assert_eq!(desk.vault.names(), ["database"]);

    desk.sign_in(Provider::Teams, "teams-soon").await.unwrap();
    let before = desk.found("Papaya").await;
    desk.vault.swap("live-teams", "teams-soon", "teams-revoked");
    let desk = desk.restart().await;
    assert_eq!(desk.sources.refresh(Provider::Teams).await, Err("grant"));
    assert_eq!(desk.status().await, Status::NeedsReauth);
    assert_eq!(desk.found("Papaya").await, before, "the history stays");
}

// ---------------------------------------------------------------- red team: data and writes

#[tokio::test]
async fn an_uncertain_prompt_is_never_sent_twice() {
    for (provider, play) in [
        (Provider::Openai, "openai-broken"),
        (Provider::Claude, "claude-broken"),
    ] {
        let desk = Desk::new().await;
        desk.connect(provider, play).await.unwrap();
        let id = desk.rows().await[0].1.id.clone();
        let sent = desk.inbox.reply(&id, "Kiwi").await.unwrap();
        for _ in 0..100 {
            let now = desk.inbox.message(&sent.id).await.unwrap();
            if now.outbox == Some(OutboxState::Unconfirmed) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let desk = desk.restart().await;
        tokio::time::sleep(Duration::from_millis(600)).await;
        let now = desk.inbox.message(&sent.id).await.unwrap();
        assert_eq!(now.outbox, Some(OutboxState::Unconfirmed), "{play}");
        let posts = hits(play).iter().filter(|h| h.method == "POST").count();
        assert_eq!(posts, 1, "{play}");
    }
}

#[tokio::test]
async fn accounts_never_see_each_other() {
    let desk = Desk::new().await;
    desk.connect(Provider::Mattermost, "mm-alone")
        .await
        .unwrap();
    desk.connect(Provider::Slack, "slack-alone").await.unwrap();
    desk.connect(Provider::Openai, "openai-alone")
        .await
        .unwrap();
    let rows = desk.rows().await;
    let model = rows
        .iter()
        .find(|(_, r)| r.account_id == "live-openai")
        .unwrap();
    desk.inbox.reply(&model.1.id, "Kiwi").await.unwrap();
    for _ in 0..100 {
        if desk.found("Respuesta").await == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for (play, host) in [
        ("mm-alone", "mm.test"),
        ("slack-alone", "slack.com"),
        ("openai-alone", "api.openai.com"),
    ] {
        assert!(hits(play).iter().all(|h| h.host == host), "{play}");
    }
    let prompts = hits("openai-alone");
    let prompt = prompts.iter().find(|h| h.method == "POST").unwrap();
    assert_eq!(prompt.json()["store"], false);
    assert!(prompt.body.contains("Kiwi") && !prompt.body.contains("Papaya"));
    // Nothing readable on disk while everything is open.
    for file in std::fs::read_dir(desk.dir.path()).unwrap() {
        let path = file.unwrap().path();
        // Windows lets nobody read these two while the inbox is open. They hold no text.
        if cfg!(windows) && (path.ends_with("inbox.lock") || path.ends_with("inbox.db-shm")) {
            continue;
        }
        let data = std::fs::read(path).unwrap();
        for secret in ["Papaya", "Kiwi", "mm-alone", "slack-alone", "openai-alone"] {
            assert!(!data.windows(secret.len()).any(|w| w == secret.as_bytes()));
        }
    }
}

// ---------------------------------------------------------------- the account of the suite

fn stored(vault: &Memory) -> Option<String> {
    let raw = vault.read("sielio").unwrap()?;
    Some(String::from_utf8(raw.to_vec()).unwrap())
}

#[tokio::test]
async fn the_suite_account_signs_in_follows_the_web_and_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(Memory::default());
    let open = || Sielio::open_with(dir.path(), vault.clone());
    let sielio = open();
    assert_eq!(sielio.person().await, None);
    assert_eq!(sielio.check().await, Ok(None));

    let person = sielio.enter().await.unwrap();
    assert_eq!(
        (person.name.as_str(), person.email.as_str()),
        ("Sample", "sample@example.invalid")
    );
    let token = stored(&vault).unwrap();
    let file = dir.path().join("sielio.json");
    assert!(!std::fs::read_to_string(&file).unwrap().contains(&token));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    // It stays after a restart, and a new name on the web arrives.
    let sielio = open();
    assert_eq!(sielio.person().await, Some(person.clone()));
    let answers = |status, name| {
        SESSIONS
            .lock()
            .unwrap()
            .insert(token.clone(), (status, name))
    };
    answers(200, "New name");
    assert_eq!(sielio.check().await.unwrap().unwrap().name, "New name");
    assert_eq!(open().person().await.unwrap().name, "New name");
    // A service that does not answer signs nobody out.
    answers(503, "New name");
    assert_eq!(sielio.check().await, Err("network"));
    assert!(sielio.person().await.is_some());
    // Closed from the web.
    answers(401, "New name");
    assert_eq!(sielio.check().await, Err("closed"));
    assert_eq!(sielio.person().await, None);
    assert_eq!((stored(&vault), file.exists()), (None, false));

    // Leaving closes the session at the other end too.
    sielio.enter().await.unwrap();
    let token = stored(&vault).unwrap();
    open().leave().await.unwrap();
    assert_eq!((stored(&vault), file.exists()), (None, false));
    for _ in 0..100 {
        if !SESSIONS.lock().unwrap().contains_key(&token) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the session is still open");
}

#[tokio::test]
async fn a_cancelled_or_repeated_sign_in_leaves_one_session_at_most() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(Memory::default());
    let sielio = Sielio::open_with(dir.path(), vault.clone());
    let (entered, ()) = tokio::join!(biased; sielio.enter(), sielio.cancel());
    assert_eq!(entered, Err("cancelled"));
    assert_eq!((stored(&vault), sielio.person().await), (None, None));

    let (first, second) = tokio::join!(biased; sielio.enter(), sielio.enter());
    assert_eq!(first, Err("cancelled"));
    assert_eq!(sielio.person().await, second.ok());
    assert!(stored(&vault).is_some());
}
