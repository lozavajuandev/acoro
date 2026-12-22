// SPDX-License-Identifier: GPL-3.0-or-later
//! Small read-only snapshots. Never follow provider-supplied URLs or render remote markup.
use super::*;
use url::Url;

const GOOGLE: &str = "https://chat.googleapis.com/v1/spaces";
const TEAMS: &str = "https://graph.microsoft.com/v1.0/chats";

pub async fn read(provider: Provider, access: &str) -> Result<Vec<Event>> {
    let client = http::client()?;
    let google = provider == Provider::GoogleChat;
    let request = if google {
        client.get(GOOGLE).query(&[("pageSize", "8")])
    } else {
        client.get(TEAMS).query(&[
            ("$top", "8"),
            ("$orderby", "lastMessagePreview/createdDateTime desc"),
        ])
    };
    let list = http::response(request.bearer_auth(access)).await?;
    let mut tasks = vec![];
    for room in entries(&list, if google { "spaces" } else { "value" })?
        .iter()
        .take(8)
    {
        let id = if google {
            room["name"]
                .as_str()
                .and_then(|s| s.strip_prefix("spaces/"))
        } else {
            room["id"].as_str()
        };
        let Some(id) = id
            .filter(|id| !id.is_empty() && *id != "." && *id != ".." && !id.contains(['/', '\\']))
        else {
            continue;
        };
        let mut url = Url::parse(if google { GOOGLE } else { TEAMS }).map_err(|_| "format")?;
        url.path_segments_mut()
            .map_err(|_| "format")?
            .push(id)
            .push("messages");
        let request = if google {
            client
                .get(url)
                .query(&[("pageSize", "15"), ("orderBy", "createTime DESC")])
        } else {
            client
                .get(url)
                .query(&[("$top", "15"), ("$orderby", "createdDateTime desc")])
        }
        .bearer_auth(access);
        let topic = room[if google { "displayName" } else { "topic" }]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let id = id.to_owned();
        tasks.push(async move {
            let data = http::response(request).await?;
            // Untrusted markup is parsed away from the threads that run the app.
            tokio::task::spawn_blocking(move || parse(google, &id, &topic, &data))
                .await
                .map_err(|_| "format")?
        });
    }
    Ok(http::rooms(tasks).await?.into_iter().flatten().collect())
}

fn entries<'a>(data: &'a Value, key: &str) -> Result<&'a [Value]> {
    match data.get(key) {
        Some(Value::Array(items)) => Ok(items),
        None if key != "value" && data.is_object() => Ok(&[]),
        _ => Err("format"),
    }
}
/// The text of a message in HTML. The time and the stack the parser needs grow with the number
/// of tags, so markup nobody writes by hand only gets its tags removed.
fn text_of(html: &str) -> Option<String> {
    if html.matches('<').count() <= 400
        && let Ok(text) =
            html2text::config::plain_no_decorate().string_from_read(html.as_bytes(), 120)
    {
        return Some(text);
    }
    let mut text = String::new();
    for piece in html.split('<') {
        // Before the first tag there is no '>' to look for.
        text.push_str(piece.split_once('>').map_or(piece, |(_, after)| after));
        if text.len() > 48_000 {
            break;
        }
    }
    Some(text)
}
fn parse(google: bool, id: &str, topic: &str, data: &Value) -> Result<Vec<Event>> {
    let mut events = vec![];
    let mut title = topic.to_owned();
    for m in entries(data, if google { "messages" } else { "value" })?
        .iter()
        .take(15)
        .rev()
    {
        let Some((author, event)) = item(google, id, m) else {
            continue;
        };
        if topic.is_empty() {
            title = author
        }
        events.push(event);
    }
    if !events.is_empty() {
        events.insert(0, conversation(id, ConversationKind::Group, &title))
    }
    Ok(events)
}
/// One message, or nothing when it was deleted, has no text or is not well formed.
fn item(google: bool, id: &str, m: &Value) -> Option<(String, Event)> {
    if !m["deletedDateTime"].is_null() || !m["deleteTime"].is_null() {
        return None;
    }
    let raw = if google {
        &m["text"]
    } else {
        &m["body"]["content"]
    };
    let raw = raw.as_str()?;
    let text = if !google && m["body"]["contentType"] == "html" {
        text_of(raw)?
    } else {
        raw.to_owned()
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let sender = if google {
        &m["sender"]
    } else {
        &m["from"]["user"]
    };
    let author = sender["displayName"]
        .as_str()
        .or_else(|| sender["name"].as_str())
        .unwrap_or(if google { "Google Chat" } else { "Teams" });
    let remote = m[if google { "name" } else { "id" }].as_str()?;
    let sent = m[if google {
        "createTime"
    } else {
        "createdDateTime"
    }]
    .as_str()?;
    sent.parse::<jiff::Timestamp>().ok()?;
    let event = message(id, &format!("{id}:{remote}"), author, text, sent);
    Some((author.to_owned(), event))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_only_with_distinct_ids_per_chat() {
        let data = json!({"value":[{"id":"1","createdDateTime":"2026-01-01T00:00:00Z","from":{"user":{"displayName":"Sample"}},"body":{"contentType":"html","content":"<b>Hello</b><img src='https://example.invalid/pixel'>"}}]});
        let a = parse(false, "one", "", &data).unwrap();
        let b = parse(false, "two", "", &data).unwrap();
        let (Event::MessageUpsert(first), Event::MessageUpsert(second)) = (&a[1], &b[1]) else {
            panic!()
        };
        assert_ne!(first.remote_id, second.remote_id);
        assert!(first.body.text.contains("Hello"));
        assert!(!first.body.text.contains("example.invalid"));
        assert!(!first.body.text.contains("<b>"));
        let g=parse(true,"space","Sample",&json!({"messages":[{"name":"spaces/sample/messages/1","text":"Hello","createTime":"2026-01-01T00:00:00Z","sender":{"name":"users/sample"}}]})).unwrap();
        assert_eq!(g.len(), 2);
        assert!(parse(true, "empty", "", &json!({})).unwrap().is_empty());
    }
    #[test]
    fn markup_at_the_limit_and_past_it_still_reads() {
        for tags in [380, 401, 100_000] {
            let html = format!("{}Hello<br>there", "<b>".repeat(tags));
            let start = std::time::Instant::now();
            let text = text_of(&html).unwrap();
            assert!(text.contains("Hello") && !text.contains('<'), "{tags}");
            assert!(start.elapsed().as_secs() < 5, "{tags}");
        }
    }
}
