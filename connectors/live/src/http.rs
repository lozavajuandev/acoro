// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use reqwest::{Client, RequestBuilder, redirect::Policy};
use std::time::Duration;

pub(super) fn client() -> Result<Client> {
    Client::builder()
        .redirect(Policy::none())
        .https_only(true)
        .timeout(Duration::from_secs(26))
        .connect_timeout(Duration::from_secs(8))
        .retry(reqwest::retry::never())
        .build()
        .map_err(|_| "network")
}
pub(super) async fn response(request: RequestBuilder) -> Result<Value> {
    let mut res = request.send().await.map_err(|_| "network")?;
    match res.status().as_u16() {
        200..=299 => {}
        401 | 403 => return Err("auth"),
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
    pub(super) async fn slack(&self, secret: &str) -> Result<Vec<Event>> {
        let request = client()?
            .get("https://slack.com/api/conversations.history")
            .query(&[("channel", self.target.as_str()), ("limit", "15")]);
        slack_events(&self.target, &response(request.bearer_auth(secret)).await?)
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

fn slack_events(channel: &str, data: &Value) -> Result<Vec<Event>> {
    if data["ok"] != true {
        return Err(match data["error"].as_str() {
            Some("ratelimited") => "limit",
            Some("invalid_auth" | "token_revoked" | "token_expired") => "auth",
            _ => "channel",
        });
    }
    let mut events = vec![conversation(channel, ConversationKind::Channel, channel)];
    for msg in data["messages"].as_array().ok_or("format")?.iter().rev() {
        let Some(text) = msg["text"].as_str().filter(|t| !t.is_empty()) else {
            continue;
        };
        let ts = msg["ts"].as_str().ok_or("format")?;
        let (secs, micro) = ts.split_once('.').ok_or("format")?;
        let nanos = format!("{micro:0<9}").parse().map_err(|_| "format")?;
        let at = jiff::Timestamp::new(secs.parse().map_err(|_| "format")?, nanos)
            .map_err(|_| "format")?;
        let author = msg["username"]
            .as_str()
            .or(msg["user"].as_str())
            .unwrap_or("Slack");
        events.push(message(channel, ts, author, text, &at.to_string()));
    }
    Ok(events)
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
    fn slack_orders_results_without_losing_remote_ids() {
        let events=slack_events("C123456",&json!({"ok":true,"messages":[{"ts":"1700000001.000021","text":"two"},{"ts":"1700000000.120400","text":"one"}]})).unwrap();
        let Event::MessageUpsert(first) = &events[1] else {
            panic!()
        };
        assert_eq!(first.remote_id, "1700000000.120400");
        assert_eq!(first.body.text, "one");
        assert_eq!(
            slack_events("C123456", &json!({"ok":false,"error":"missing_scope"})),
            Err("channel")
        );
    }
}
