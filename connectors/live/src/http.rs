// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use reqwest::{Client, ClientBuilder, RequestBuilder, redirect::Policy};
use std::time::Duration;

/// The network policy of every connector: HTTPS only, no redirects, no blind retries.
pub(super) fn builder() -> ClientBuilder {
    Client::builder()
        .redirect(Policy::none())
        .https_only(true)
        .timeout(Duration::from_secs(26))
        .connect_timeout(Duration::from_secs(8))
        .retry(reqwest::retry::never())
}
pub(super) fn client() -> Result<Client> {
    let builder = builder();
    #[cfg(test)]
    let builder = e2e::route(builder);
    builder.build().map_err(|_| "network")
}
pub(super) async fn response(request: RequestBuilder) -> Result<Value> {
    read(request.send().await.map_err(|_| "network")?).await
}
/// Hands something over. Without a connection it surely did not arrive, so it can wait. Without
/// an answer nobody knows, and it is never sent again blindly.
pub(super) async fn deliver(request: RequestBuilder) -> RpcResult<Value> {
    let unknown = |why: &str| RpcError::outcome_unknown(why);
    let answer = request.send().await.map_err(|error| {
        if error.is_connect() {
            unsent("network")
        } else {
            unknown("network")
        }
    })?;
    read(answer).await.map_err(|why| match why {
        "network" | "format" => unknown(why),
        why => unsent(why),
    })
}
/// What a failure means when nothing was handed over.
pub(super) fn unsent(why: &'static str) -> RpcError {
    let code = match why {
        "network" => codes::NOT_CONNECTED,
        "limit" => codes::RATE_LIMITED,
        "auth" => codes::NEEDS_REAUTH,
        _ => codes::REJECTED,
    };
    RpcError::new(code, why)
}
async fn read(mut res: reqwest::Response) -> Result<Value> {
    match res.status().as_u16() {
        200..=299 => {}
        401 => return Err("auth"),
        403 => return Err("denied"),
        429 => return Err("limit"),
        400..=499 => return Err("invalid"),
        _ => return Err("network"),
    }
    let mut raw = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "network")? {
        if raw.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err("format");
        }
        raw.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&raw).map_err(|_| "format")
}
/// One unreadable room or message never hides the others. Problems of the whole account, such
/// as an expired credential or no network, still stop the update.
pub(super) fn readable<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err("denied" | "invalid" | "format") => Ok(None),
        Err(error) => Err(error),
    }
}
/// Reads every room at once. It fails only when none of them can be read.
pub(super) async fn rooms<T: Send + 'static>(
    tasks: impl IntoIterator<Item = impl Future<Output = Result<T>> + Send + 'static>,
) -> Result<Vec<T>> {
    let mut set: tokio::task::JoinSet<_> = tasks.into_iter().collect();
    let total = set.len();
    let mut read = vec![];
    while let Some(room) = set.join_next().await {
        read.extend(readable(room.map_err(|_| "format").flatten())?);
    }
    if read.is_empty() && total > 0 {
        return Err("denied");
    }
    Ok(read)
}

impl Live {
    fn auth(&self, r: RequestBuilder) -> RequestBuilder {
        if self.provider == Provider::Claude {
            r.header("x-api-key", self.secret.as_str())
                .header("anthropic-version", "2023-06-01")
        } else {
            r.bearer_auth(self.secret.as_str())
        }
    }
    pub(super) async fn check_model(&self) -> Result<()> {
        let base = if self.provider == Provider::Claude {
            "https://api.anthropic.com/v1/models/"
        } else {
            "https://api.openai.com/v1/models/"
        };
        let result = response(self.auth(client()?.get(format!("{base}{}", self.target)))).await?;
        result["id"].as_str().ok_or("format")?;
        Ok(())
    }
    pub(super) async fn slack(&self, secret: &str) -> Result<Batch> {
        let client = client()?;
        let who = response(
            client
                .get("https://slack.com/api/auth.test")
                .bearer_auth(secret),
        )
        .await?;
        slack_ok(&who)?;
        let me = who["user_id"].as_str().ok_or("format")?;
        let team = who["team_id"].as_str().ok_or("format")?;
        let request = client
            .get("https://slack.com/api/conversations.history")
            .query(&[("channel", self.target.as_str()), ("limit", "15")]);
        let data = response(request.bearer_auth(secret)).await?;
        Ok(Batch {
            events: slack_events(&self.target, me, &data)?,
            who: Some(format!("{team}/{me}")),
            ..Batch::default()
        })
    }
    fn request_data(&self, messages: &[Value]) -> (&'static str, Value) {
        if self.provider == Provider::Openai {
            (
                "https://api.openai.com/v1/responses",
                json!({"model":self.target,"input":messages,"store":false,"max_output_tokens":2048}),
            )
        } else {
            (
                "https://api.anthropic.com/v1/messages",
                json!({"model":self.target,"messages":messages,"max_tokens":2048}),
            )
        }
    }
    pub(super) async fn ask(&self, messages: &[Value]) -> RpcResult<String> {
        #[cfg(test)]
        if let Some(data) = &self.fixture {
            tokio::time::sleep(Duration::from_millis(4)).await;
            return reply_text(self.provider, data).ok_or_else(|| RpcError::internal("fixture"));
        }
        let (url, data) = self.request_data(messages);
        let request = client()
            .map_err(|_| RpcError::not_connected())?
            .post(url)
            .json(&data);
        let result = response(self.auth(request)).await.map_err(|e| match e {
            "network" | "format" => RpcError::outcome_unknown("no confirmed response"),
            _ => RpcError::new(codes::REJECTED, "request rejected"),
        })?;
        reply_text(self.provider, &result)
            .ok_or_else(|| RpcError::outcome_unknown("no text returned"))
    }
}
fn reply_text(provider: Provider, value: &Value) -> Option<String> {
    let blocks: Vec<_> = if provider == Provider::Openai {
        value["output"]
            .as_array()?
            .iter()
            .filter(|o| o["type"] == "message")
            .filter_map(|o| o["content"].as_array())
            .flatten()
            .collect()
    } else {
        value["content"].as_array()?.iter().collect()
    };
    let text = blocks
        .iter()
        .filter(|b| matches!(b["type"].as_str(), Some("text" | "output_text")))
        .filter_map(|b| b["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    (!text.trim().is_empty()).then_some(text)
}

pub(super) fn slack_target(value: &str) -> Result<String> {
    let input = value.trim();
    if !input.contains('/') {
        return Ok(input.to_owned());
    }
    let url = url::Url::parse(input).map_err(|_| "channel")?;
    if url.scheme() != "https" || !url.host_str().is_some_and(|s| s.ends_with(".slack.com")) {
        return Err("channel");
    }
    let segments = url.path_segments().ok_or("channel")?.collect::<Vec<_>>();
    match segments.as_slice() {
        ["archives", id, ..] | ["client", _, id, ..] => Ok(id.to_string()),
        _ => Err("channel"),
    }
}

pub(super) async fn slack_rooms(secret: &str) -> Result<Vec<(String, String)>> {
    let req = client()?
        .get("https://slack.com/api/users.conversations")
        .query(&[
            ("types", "public_channel,private_channel"),
            ("exclude_archived", "true"),
            ("limit", "200"),
        ])
        .bearer_auth(secret);
    let data = response(req).await?;
    if data["ok"] != true {
        return Err("channel");
    }
    let mut rooms: Vec<_> = data["channels"]
        .as_array()
        .ok_or("format")?
        .iter()
        .filter_map(|room| {
            Some((
                room["id"].as_str()?.to_owned(),
                room["name"].as_str()?.to_owned(),
            ))
        })
        .collect();
    rooms.sort_by(|a, b| a.1.cmp(&b.1));
    if rooms.is_empty() {
        return Err("channel");
    }
    Ok(rooms)
}

fn slack_ok(data: &Value) -> Result<()> {
    if data["ok"] == true {
        return Ok(());
    }
    Err(match data["error"].as_str() {
        Some("ratelimited") => "limit",
        Some(
            "invalid_auth" | "not_authed" | "account_inactive" | "token_revoked" | "token_expired",
        ) => "auth",
        _ => "channel",
    })
}
fn slack_events(channel: &str, me: &str, data: &Value) -> Result<Vec<Event>> {
    slack_ok(data)?;
    let kind = match channel.as_bytes().first() {
        Some(b'D') => ConversationKind::Direct,
        Some(b'G') => ConversationKind::Group,
        _ => ConversationKind::Channel,
    };
    let posts = data["messages"].as_array().ok_or("format")?;
    let mut events = vec![conversation(channel, kind, channel)];
    events.extend(
        posts
            .iter()
            .rev()
            .filter_map(|post| slack_post(channel, kind, me, post)),
    );
    Ok(events)
}
fn slack_post(channel: &str, kind: ConversationKind, me: &str, post: &Value) -> Option<Event> {
    let text = post["text"].as_str().filter(|t| !t.trim().is_empty())?;
    let ts = post["ts"].as_str()?;
    let (secs, micro) = ts.split_once('.')?;
    let nanos = format!("{micro:0<9}").parse().ok()?;
    let at = jiff::Timestamp::new(secs.parse().ok()?, nanos).ok()?;
    let calls = [&format!("<@{me}>"), "<!channel>", "<!here>", "<!everyone>"];
    // Slack escapes these three and nothing else. The ampersand goes last.
    let plain = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    // Without a user, an integration chose the name. It never passes for a person.
    let (author, name) = match post["user"].as_str() {
        Some(user) => (user.to_owned(), user.to_owned()),
        None => {
            let name = post["username"].as_str().unwrap_or("Slack");
            (format!("bot:{name}"), format!("{name} (bot)"))
        }
    };
    Some(Event::MessageUpsert(MessageUpsert {
        from_me: author == me,
        mentions_me: author != me && calls.iter().any(|call| text.contains(*call)),
        to_me: kind == ConversationKind::Direct,
        author_name: Some(name),
        ..upsert(channel, ts, &author, &plain, &at.to_string())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_transcripts_are_scoped_and_only_visible_text_is_returned() {
        let history = [json!({"role":"user","content":"hello"})];
        let model = Live::new(Provider::Openai, "test-model".into(), "fictional".into()).unwrap();
        let (_, request) = model.request_data(&history);
        assert_eq!(request["store"], false);
        assert_eq!(request["input"], json!(history));
        assert!(!request.to_string().contains("fictional"));
        assert_eq!(reply_text(Provider::Openai,&json!({"output":[{"type":"reasoning"},{"type":"message","content":[{"type":"output_text","text":"Hi"}]}]})).as_deref(),Some("Hi"));
        assert_eq!(reply_text(Provider::Claude,&json!({"content":[{"type":"thinking","text":"ignore"},{"type":"text","text":"Hello"}]})).as_deref(),Some("Hello"));
        assert!(reply_text(Provider::Claude, &json!({"content":[]})).is_none());
    }
    #[test]
    fn slack_links_only_supply_the_conversation_id() {
        assert_eq!(
            slack_target("https://sample.slack.com/archives/C123456/p123").unwrap(),
            "C123456"
        );
        assert_eq!(
            slack_target("https://app.slack.com/client/T123456/D123456").unwrap(),
            "D123456"
        );
        assert!(slack_target("https://slack.com.example.invalid/archives/C123456").is_err());
    }
    #[test]
    fn slack_orders_results_without_losing_remote_ids() {
        let events=slack_events("C123456","UME",&json!({"ok":true,"messages":[{"ts":"1700000001.000021","text":"two"},{"ts":"1700000000.120400","text":"one"}]})).unwrap();
        let Event::MessageUpsert(first) = &events[1] else {
            panic!()
        };
        assert_eq!(first.remote_id, "1700000000.120400");
        assert_eq!(first.body.text, "one");
        assert_eq!(
            slack_events(
                "C123456",
                "UME",
                &json!({"ok":false,"error":"missing_scope"})
            ),
            Err("channel")
        );
    }
}
