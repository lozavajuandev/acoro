// SPDX-License-Identifier: GPL-3.0-or-later
//! Fixed routes on the user's HTTPS server. Redirects are disabled by http::client.
use super::*;
use serde::Serialize;
use std::collections::BTreeMap;
use tokio::task::JoinSet;
use url::Url;

pub const REDIRECT: &str = "http://127.0.0.1:49372/callback";
/// Where a post of Inbox keeps the id it had in the outbox.
const OURS: &str = "sielio_client_id";
/// The channels read when connecting, and again when the person asks.
const RECENT: usize = 8;
/// The channels read at once. The others wait for the next update, which comes soon.
const AT_ONCE: usize = 16;
/// A server of several computers may finish saving a post a little after a later one.
const MARGIN: i64 = 10_000;
/// What the server gives at most of what changed in a channel. It does not say which part.
const MOST: usize = 1000;

pub fn server(input: &str) -> Result<String> {
    let url = Url::parse(input.trim()).map_err(|_| "server")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query().is_some()
        || url.as_str().len() > 254
        || url.path().contains('%')
    {
        return Err("server");
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub async fn register(base: &str) -> Result<String> {
    let request=http::client()?.post(format!("{base}/api/v4/oauth/apps/register")).json(&json!({
        "client_name":"Sielio Inbox", "redirect_uris":[REDIRECT], "token_endpoint_auth_method":"none",
        "grant_types":["authorization_code"], "response_types":["code"]
    }));
    let data = http::response(request).await.map_err(|_| "registration")?;
    if data["client_secret"]
        .as_str()
        .is_some_and(|s| !s.is_empty())
    {
        return Err("registration");
    }
    data["client_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or("registration")
}

/// How far a channel was read.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Mark {
    /// When its last post was written, in milliseconds.
    at: i64,
    /// How many posts it had, if the server counts them.
    n: Option<i64>,
    /// The inbox has messages of it.
    told: bool,
}
impl Mark {
    fn of(room: &Value) -> Self {
        Self {
            at: room["last_post_at"].as_i64().unwrap_or(0),
            n: room["total_msg_count"].as_i64(),
            told: false,
        }
    }
    fn behind(self, now: Self) -> bool {
        now.at > self.at || matches!((self.n, now.n), (Some(a), Some(b)) if a != b)
    }
}

/// Whose account this is.
struct Me {
    id: String,
    /// `@username`, in lower case.
    handle: String,
}
struct Room {
    id: String,
    title: String,
    kind: ConversationKind,
    /// The other person of a direct chat.
    other: Option<String>,
    /// Only what changed after this was asked for.
    since: Option<i64>,
    posts: Vec<Value>,
}
fn key(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// What changed in every channel since `cursor`. With `whole`, the latest ones are read again even
/// if nothing is new. Reading here never marks anything as read there, and asking this way does
/// not show the person as online, as an open WebSocket would.
pub async fn read(target: &str, secret: &str, cursor: Option<&str>, whole: bool) -> Result<Batch> {
    let base = format!("{}/api/v4", server(target)?);
    let client = http::client()?;
    let get = |path: String| client.get(format!("{base}{path}")).bearer_auth(secret);
    let marks: BTreeMap<String, Mark> = cursor
        .and_then(|c| serde_json::from_str(c).ok())
        .unwrap_or_default();
    // Before there were marks, only the time of the last update was kept.
    let last = cursor
        .and_then(|c| c.parse::<jiff::Timestamp>().ok())
        .map(|at| Mark {
            at: at.as_millisecond(),
            ..Mark::default()
        });
    let first = marks.is_empty() && last.is_none();

    let list = http::response(get("/users/me/channels".into())).await?;
    let mut list: Vec<_> = list
        .as_array()
        .ok_or("format")?
        .iter()
        .filter(|room| {
            room["delete_at"].as_i64().unwrap_or(0) == 0 && room["last_post_at"].as_i64() != Some(0)
        })
        .filter_map(|room| Some((key(&room["id"])?, Mark::of(room), room)))
        .collect();
    list.sort_by_key(|(_, now, _)| std::cmp::Reverse(now.at));
    let mut seen = BTreeMap::new();
    let mut due = vec![];
    for (place, (id, mut now, data)) in list.into_iter().enumerate() {
        let before = marks.get(id).copied().or(last);
        now.told = before.is_some_and(|b| b.told);
        let news = !first && before.is_none_or(|b| b.behind(now));
        if !news && !(place < RECENT && (first || whole)) {
            seen.insert(id.to_owned(), now);
        } else if due.len() < AT_ONCE {
            due.push((data, before.filter(|_| news), before, now));
        } else if let Some(before) = before {
            seen.insert(id.to_owned(), before);
        }
    }
    if due.is_empty() && !first && !whole {
        return batch(vec![], None, &seen);
    }

    let user = http::response(get("/users/me".into())).await?;
    let me = Me {
        id: key(&user["id"]).ok_or("format")?.to_owned(),
        handle: format!(
            "@{}",
            user["username"].as_str().ok_or("format")?.to_lowercase()
        ),
    };
    let mut tasks = JoinSet::new();
    for (data, from, before, now) in due {
        let Some(mut room) = room(&me, data) else {
            continue;
        };
        let ask = get(format!("/channels/{}/posts", room.id));
        room.since = from.map(|mark| (mark.at - MARGIN).max(1));
        tasks.spawn(async move {
            let posts = page(ask, room.since).await;
            (room, before, now, posts)
        });
    }
    let mut rooms = vec![];
    let mut failed = None;
    while let Some(done) = tasks.join_next().await {
        let (mut room, before, now, posts) = done.map_err(|_| "format")?;
        match posts {
            Ok(posts) => {
                room.posts = posts;
                rooms.push((room, now));
            }
            Err("auth") => return Err("auth"),
            // It would say the same again. The others are still good.
            Err(why @ ("denied" | "invalid" | "format")) => {
                failed = failed.or(Some(why));
                seen.insert(room.id, now);
            }
            // It stays behind, so the next update reads it.
            Err(why) => {
                failed = Some(why);
                if let Some(before) = before {
                    seen.insert(room.id, before);
                }
            }
        }
    }
    if let Some(why) = failed.filter(|_| first && rooms.is_empty()) {
        return Err(match why {
            "network" | "limit" => why,
            _ => "denied",
        });
    }

    let mut people: Vec<_> = rooms
        .iter()
        .flat_map(|(r, _)| {
            r.posts
                .iter()
                .filter_map(|p| key(&p["user_id"]))
                .chain(r.other.as_deref())
        })
        .filter(|id| *id != me.id)
        .collect();
    people.sort_unstable();
    people.dedup();
    let mut names = HashMap::new();
    if !people.is_empty() {
        let request = client
            .post(format!("{base}/users/ids"))
            .bearer_auth(secret)
            .json(&people);
        // Without names the messages still arrive, under the id of who wrote them.
        if let Some(Value::Array(list)) = http::readable(http::response(request).await)? {
            names.extend(
                list.iter()
                    .filter_map(|u| Some((key(&u["id"])?.to_owned(), full_name(u)?))),
            );
        }
    }
    let mut all = vec![];
    for (room, mut now) in rooms {
        let events = events(&me, &names, &room, now.told);
        now.told |= !events.is_empty();
        all.extend(events);
        seen.insert(room.id, now);
    }
    batch(all, Some(me.id), &seen)
}
fn batch(events: Vec<Event>, who: Option<String>, seen: &BTreeMap<String, Mark>) -> Result<Batch> {
    Ok(Batch {
        events,
        who,
        cursor: Some(serde_json::to_string(seen).map_err(|_| "format")?),
        ..Batch::default()
    })
}
/// The posts that changed in a channel since a time, or its latest ones.
async fn page(ask: reqwest::RequestBuilder, since: Option<i64>) -> Result<Vec<Value>> {
    let again = ask.try_clone().ok_or("format")?;
    if let Some(since) = since {
        match http::response(ask.query(&[("since", since)])).await {
            // Too much changed to know that it is all here: the latest posts say more.
            Err("format") => {}
            Ok(data) if data["order"].as_array().is_some_and(|o| o.len() >= MOST) => {}
            answer => return posts(&answer?),
        }
    }
    let size = if since.is_some() { 60 } else { 15 };
    posts(&http::response(again.query(&[("per_page", size)])).await?)
}

/// Answers in the thread of the last message, or in the chat itself when it has no channel.
pub async fn send(
    target: &str,
    secret: &str,
    p: MessageSendParams,
) -> RpcResult<MessageSendResult> {
    let base = format!("{}/api/v4", server(target).map_err(http::unsent)?);
    let client = http::client().map_err(http::unsent)?;
    let get =
        |path: String| http::response(client.get(format!("{base}{path}")).bearer_auth(secret));
    let id = json!(p.conversation_id);
    let room = key(&id).ok_or_else(|| http::unsent("invalid"))?;
    let last = p.reply_to.map(|id| json!(id));
    let last = last.as_ref().and_then(key);
    let (channel, asked) = tokio::join!(get(format!("/channels/{room}")), async {
        match last {
            Some(id) => get(format!("/posts/{id}")).await.map(Some),
            None => Ok(None),
        }
    });
    let channel = channel.map_err(http::unsent)?;
    let private = matches!(channel["type"].as_str(), Some("D" | "G"));
    let root = match asked {
        Ok(None) => None,
        Ok(Some(post)) if post["channel_id"] == room => match key(&post["root_id"]) {
            Some(root) => Some(root.to_owned()),
            None => last.filter(|_| !private).map(str::to_owned),
        },
        // It was deleted. In a channel the answer would lose its place.
        Err("invalid") if private => None,
        Ok(Some(_)) | Err("invalid") => return Err(http::unsent("gone")),
        Err(why) => return Err(http::unsent(why)),
    };
    let post = http::deliver(
        client
            .post(format!("{base}/posts"))
            .bearer_auth(secret)
            .json(&json!({
                "channel_id": room, "message": p.body.text, "root_id": root.unwrap_or_default(),
                "pending_post_id": p.client_id, "props": {OURS: p.client_id},
            })),
    )
    .await?;
    let remote_id = key(&post["id"]).ok_or_else(|| RpcError::outcome_unknown("format"))?;
    Ok(MessageSendResult {
        remote_id: remote_id.into(),
        sent_at: time(&post, "create_at")
            .unwrap_or_else(jiff::Timestamp::now)
            .to_string(),
    })
}
/// Whether a post of Inbox is there, when its server never answered.
pub async fn find(
    target: &str,
    secret: &str,
    p: MessageLookupParams,
) -> RpcResult<MessageLookupResult> {
    let base = format!("{}/api/v4", server(target).map_err(http::unsent)?);
    let id = json!(p.conversation_id);
    let room = key(&id).ok_or_else(|| http::unsent("invalid"))?;
    let start = p.since.parse::<jiff::Timestamp>().unwrap_or_default();
    // The clocks of both computers may differ.
    let since = (start.as_millisecond() - 600_000).max(1).to_string();
    let request = http::client()
        .map_err(http::unsent)?
        .get(format!("{base}/channels/{room}/posts"))
        .query(&[("since", since)])
        .bearer_auth(secret);
    let data = http::response(request).await.map_err(http::unsent)?;
    let posts = data["posts"]
        .as_object()
        .ok_or_else(|| http::unsent("network"))?;
    // Others can copy the mark of a post, but only after it is there.
    let ours = posts
        .values()
        .filter(|post| post["props"][OURS] == p.client_id.as_str())
        .min_by_key(|post| post["create_at"].as_i64());
    Ok(MessageLookupResult {
        found: ours.is_some(),
        remote_id: ours.and_then(|post| key(&post["id"])).map(str::to_owned),
        sent_at: ours
            .and_then(|post| time(post, "create_at"))
            .map(|at| at.to_string()),
    })
}

fn time(post: &Value, field: &str) -> Option<jiff::Timestamp> {
    let at = post[field].as_i64().filter(|at| *at > 0)?;
    jiff::Timestamp::from_millisecond(at).ok()
}
fn full_name(user: &Value) -> Option<String> {
    let part = |key: &str| user[key].as_str().unwrap_or("").trim();
    let full = format!("{} {}", part("first_name"), part("last_name"));
    [full.trim(), part("username")]
        .into_iter()
        .find(|s| !s.is_empty())
        .map(str::to_owned)
}
fn room(me: &Me, data: &Value) -> Option<Room> {
    let id = key(&data["id"])?.to_owned();
    let name = data["name"].as_str().unwrap_or("");
    let kind = match data["type"].as_str() {
        Some("D") => ConversationKind::Direct,
        Some("G") => ConversationKind::Group,
        _ => ConversationKind::Channel,
    };
    // The name of a direct chat is both ids. In a chat with oneself they are the same.
    let other = (kind == ConversationKind::Direct)
        .then(|| name.split("__").find(|id| *id != me.id).unwrap_or(&me.id))
        .and_then(|id| key(&json!(id)).map(str::to_owned));
    let title = [data["display_name"].as_str().unwrap_or(""), name]
        .into_iter()
        .find(|s| !s.trim().is_empty())
        .unwrap_or("Mattermost")
        .to_owned();
    Some(Room {
        id,
        title,
        kind,
        other,
        since: None,
        posts: vec![],
    })
}
/// The posts of a page, oldest first.
fn posts(data: &Value) -> Result<Vec<Value>> {
    Ok(data["order"]
        .as_array()
        .ok_or("format")?
        .iter()
        .take(MOST)
        .rev()
        .filter_map(|id| {
            let mut post = data["posts"].get(key(id)?)?.clone();
            post.as_object_mut()?.insert("id".into(), id.clone());
            Some(post)
        })
        .collect())
}
fn events(me: &Me, names: &HashMap<String, String>, room: &Room, told: bool) -> Vec<Event> {
    let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_owned());
    // An answer or a reaction also touches an old post, which is not news.
    let since = room.since.unwrap_or(0);
    let news = |p: &&Value| {
        let mut times = ["create_at", "edit_at"]
            .iter()
            .filter_map(|k| p[k].as_i64());
        times.any(|at| at > since)
    };
    let messages: Vec<_> = room
        .posts
        .iter()
        .filter(news)
        .filter_map(|p| post(me, name, room, p))
        .collect();
    let mut gone = vec![];
    if told {
        let removed = room.posts.iter().filter(|p| time(p, "delete_at").is_some());
        gone.extend(removed.filter_map(|p| {
            Some(Event::MessageDelete(MessageDelete {
                conversation_id: room.id.clone(),
                remote_id: key(&p["id"])?.to_owned(),
            }))
        }));
    }
    if messages.is_empty() {
        return gone;
    }
    let mut batch = vec![];
    if let Some(other) = &room.other {
        batch.push(Event::IdentityUpsert(IdentityUpsert {
            identity_id: other.clone(),
            name: name(other),
            address: None,
            // Only members of the same server can write here.
            contact: Some(true),
            is_me: (*other == me.id).then_some(true),
        }));
    }
    batch.push(Event::ConversationUpsert(ConversationUpsert {
        counterpart: room.other.clone(),
        ..describe(&room.id, room.kind, &room.title)
    }));
    batch.extend(messages);
    batch.extend(gone);
    batch
}
fn post(me: &Me, name: impl Fn(&str) -> String, room: &Room, p: &Value) -> Option<Event> {
    if p["delete_at"].as_i64().unwrap_or(0) > 0
        || p["type"].as_str().is_some_and(|t| t.starts_with("system_"))
    {
        return None;
    }
    let text = &words(p)?;
    let user = key(&p["user_id"])?;
    // Any member can attach `override_username` to a post. Only integrations may use it, under an
    // identity of their own, so the person behind the webhook keeps their name.
    let props = &p["props"];
    let hook = props["from_webhook"] == "true" || props["from_webhook"] == true;
    let (author, author_name) = match props["override_username"].as_str() {
        Some(chosen) if hook => (format!("bot:{user}:{chosen}"), format!("{chosen} (bot)")),
        _ if hook => (format!("bot:{user}"), format!("{} (bot)", name(user))),
        _ => (user.to_owned(), name(user)),
    };
    let from_me = author == me.id;
    Some(Event::MessageUpsert(MessageUpsert {
        author_name: Some(author_name),
        from_me,
        mentions_me: !from_me && mentions(text, &me.handle),
        to_me: room.kind == ConversationKind::Direct,
        reply_to: key(&p["root_id"]).map(str::to_owned),
        edited_at: time(p, "edit_at").map(|at| at.to_string()),
        client_id: from_me
            .then(|| props[OURS].as_str().filter(|id| id.len() <= 64))
            .flatten()
            .map(str::to_owned),
        ..upsert(
            &room.id,
            key(&p["id"])?,
            &author,
            text,
            &time(p, "create_at")?.to_string(),
        )
    }))
}
/// All that a post says: its text, the cards of an integration and the names of its files.
fn words(p: &Value) -> Option<String> {
    let said = |value: &Value| {
        let text = value.as_str().filter(|s| !s.trim().is_empty());
        text.map(str::to_owned)
    };
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let mut parts: Vec<_> = said(&p["message"]).into_iter().collect();
    for card in list(&p["props"]["attachments"]) {
        let before = parts.len();
        parts.extend(
            ["pretext", "title", "text"]
                .iter()
                .filter_map(|k| said(&card[k])),
        );
        for field in list(&card["fields"]) {
            let both: Vec<_> = ["title", "value"]
                .iter()
                .filter_map(|k| said(&field[k]))
                .collect();
            parts.extend((!both.is_empty()).then(|| both.join(": ")));
        }
        if parts.len() == before {
            parts.extend(said(&card["fallback"]));
        }
    }
    let files = list(&p["metadata"]["files"]);
    parts.extend(
        files
            .iter()
            .filter_map(|f| Some(format!("📎 {}", said(&f["name"])?))),
    );
    (!parts.is_empty()).then(|| parts.join("\n"))
}
fn mentions(text: &str, handle: &str) -> bool {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || "@._-".contains(c)))
        .map(|word| word.trim_end_matches(['.', '-', '_']))
        .any(|word| {
            word == handle.trim_end_matches(['.', '-', '_'])
                || ["@all", "@channel", "@here"].contains(&word)
        })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_rejects_plaintext_and_ambiguous_targets() {
        for t in [
            "http://example.invalid",
            "https://a@example.invalid",
            "file:///tmp",
            "https://example.invalid/#x",
            "https://example.invalid/?q=test",
        ] {
            assert!(server(t).is_err())
        }
        assert_eq!(
            server("https://example.invalid/chat/").unwrap(),
            "https://example.invalid/chat"
        );
    }
    #[test]
    fn ignores_deleted_and_system_posts() {
        let me = Me {
            id: "me".into(),
            handle: "@jay".into(),
        };
        let mut chat = room(&me, &json!({"id":"sample","name":"Sample","type":"O"})).unwrap();
        chat.posts = posts(&json!({"order":["del","sys","one"],"posts":{"one":{"user_id":"ana","message":"Hello","create_at":1767225600000_i64},"del":{"user_id":"ana","message":"Deleted","create_at":1,"delete_at":1},"sys":{"user_id":"ana","create_at":1,"type":"system_join_channel","message":"Join"}}})).unwrap();
        let items = events(&me, &HashMap::new(), &chat, false);
        assert_eq!(items.len(), 2);
        let Event::MessageUpsert(msg) = &items[1] else {
            panic!()
        };
        assert_eq!(msg.body.text, "Hello");
    }
    #[test]
    fn a_post_without_text_still_says_something() {
        let file = json!({"message":" ","metadata":{"files":[{"name":"plano.pdf"},{"id":"x"}]}});
        assert_eq!(words(&file).unwrap(), "📎 plano.pdf");
        let card = json!({"message":"","props":{"attachments":[
            {"title":"Pedido 12","fields":[{"title":"Total","value":"3"},{"short":true}],"fallback":"no"},
            {"fallback":"Solo resumen"}, 7]}});
        assert_eq!(words(&card).unwrap(), "Pedido 12\nTotal: 3\nSolo resumen");
        let both = json!({"message":"Mira","metadata":{"files":[{"name":"a.png"}]}});
        assert_eq!(words(&both).unwrap(), "Mira\n📎 a.png");
        assert_eq!(
            words(&json!({"message":"","props":{"attachments":"x"}})),
            None
        );
    }
    #[test]
    fn a_mention_is_the_whole_handle() {
        for text in ["@jay", "Hola @Jay, ¿vienes?", "gracias @jay.", "(@here) ya"] {
            assert!(mentions(text, "@jay"), "{text}");
        }
        for text in ["jay", "@jayson", "a@jay.example", "@jay.perez"] {
            assert!(!mentions(text, "@jay"), "{text}");
        }
    }
}
