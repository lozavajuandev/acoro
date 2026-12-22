// SPDX-License-Identifier: GPL-3.0-or-later
//! Claude Code. `claude agents --json` says which sessions are open and how they go. The text
//! comes from the files of the last week: their format is internal and may change with any
//! version, so a line that is not understood is skipped.
use super::*;
use std::io::Write as _;

const SCRIPT: &[u8] = include_bytes!("claude.pl");

/// The sessions of the last week, and the mark that tells whether Codex has news.
pub(super) async fn read(
    machine: &Machine,
    before: &Seen,
    now: i64,
) -> Result<(Vec<Found>, String)> {
    let mut input = SCRIPT.to_vec();
    for (session, mark) in before.of(machine, Agent::Claude) {
        writeln!(input, "{session} {}", mark.read).map_err(|_| "format")?;
    }
    let answer = machine.run("perl -", &input).await?;
    let known = |session: &str| before.get(machine, Agent::Claude, session);
    parse(&answer, known, now)
}
fn parse<'a>(
    answer: &[u8],
    known: impl Fn(&str) -> Option<&'a Mark>,
    now: i64,
) -> Result<(Vec<Found>, String)> {
    let mut live = HashMap::new();
    let mut codex = None;
    let mut all: Vec<Found> = vec![];
    for line in answer.split(|b| *b == b'\n') {
        let Some((first, rest)) = line.split_first() else {
            continue;
        };
        match first {
            b'!' => live = open(rest),
            b'%' => codex = Some(String::from_utf8_lossy(rest).into_owned()),
            b'#' => {
                let head = std::str::from_utf8(rest).map_err(|_| "format")?;
                let (session, read) = head.split_once(' ').ok_or("format")?;
                let mut mark = known(session).cloned().unwrap_or_default();
                mark.read = read.parse().map_err(|_| "format")?;
                all.push(Found {
                    agent: Agent::Claude,
                    session: session.into(),
                    mark,
                    said: vec![],
                });
            }
            b'{' => {
                if let (Some(found), Ok(line)) = (all.last_mut(), serde_json::from_slice(line)) {
                    take(found, &line);
                }
            }
            _ => {}
        }
    }
    for found in &mut all {
        let status = live.get(&found.session);
        found.mark.open = status.is_some();
        let Live { works, asks, back } = status.copied().unwrap_or_default();
        found.mark.back = back;
        found.settle(known(&found.session), works, asks, now);
    }
    // The script says this before any session. Without it, the answer is not ours.
    Ok((all, codex.ok_or("format")?))
}
/// How an open session goes.
#[derive(Clone, Copy, Default)]
struct Live {
    works: bool,
    asks: bool,
    /// It runs in the background: any terminal can enter it.
    back: bool,
}
fn open(json: &[u8]) -> HashMap<String, Live> {
    let list: Vec<Value> = serde_json::from_slice(json).unwrap_or_default();
    list.iter()
        .filter_map(|s| {
            let how = s["status"].as_str().or(s["state"].as_str())?;
            let (works, asks) = match how {
                "busy" | "working" => (true, false),
                "waiting" | "blocked" => (false, true),
                "idle" => (false, false),
                // Done, failed or stopped: no program has it open.
                _ => return None,
            };
            let back = s["kind"] == "background";
            Some((
                s["sessionId"].as_str()?.to_owned(),
                Live { works, asks, back },
            ))
        })
        .collect()
}
fn take(found: &mut Found, line: &Value) {
    let mark = &mut found.mark;
    let mine = match line["type"].as_str() {
        Some("user") => true,
        Some("assistant") => false,
        // The person's own title wins over the one Claude Code writes.
        Some(kind @ ("custom-title" | "ai-title")) => {
            let own = kind == "custom-title";
            let title = line[if own { "customTitle" } else { "aiTitle" }].as_str();
            if let Some(title) = title.filter(|t| !t.trim().is_empty())
                && (own || !mark.named)
            {
                mark.title = cut(title.trim(), 120);
                mark.named = own;
            }
            return;
        }
        _ => return,
    };
    let hidden = [
        "isSidechain",
        "isMeta",
        "isCompactSummary",
        "isVisibleInTranscriptOnly",
    ];
    if hidden.iter().any(|flag| line[flag] == true) || line["promptSource"] == "system" {
        return;
    }
    let content = &line["message"]["content"];
    let text = match content.as_str() {
        Some(text) => text.to_owned(),
        None => content
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let text = if mine {
        written(&text)
    } else {
        cut(text.trim(), LONGEST)
    };
    let at = line["timestamp"]
        .as_str()
        .and_then(|t| t.parse::<jiff::Timestamp>().ok());
    let id = line["uuid"].as_str().filter(|id| plain(id));
    let (false, Some(at), Some(id)) = (text.is_empty(), at, id) else {
        return;
    };
    if let Some(dir) = line["cwd"].as_str() {
        mark.dir = dir.into();
    }
    if let Some(app) = line["entrypoint"].as_str() {
        mark.app = app.into();
    }
    // Scripts start sessions of their own, which nobody follows. Claude Code hides them too.
    mark.shown |= !mark.app.starts_with("sdk-");
    mark.last = at.as_millisecond();
    let stop = &line["message"]["stop_reason"];
    mark.ended = !mine && stop.is_string() && stop != "tool_use";
    if mark.shown {
        found.said.push(Said {
            id: format!("{}/{id}", found.session),
            mine,
            text,
            at: at.as_millisecond(),
            sent: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(kind: &str, id: &str, text: &str, extra: Value) -> String {
        let mut line = json!({"type":kind,"uuid":id,"timestamp":"2026-01-01T10:00:00Z","cwd":"/work/tienda-web","entrypoint":"cli","message":{"role":kind,"content":text}});
        for (k, v) in extra.as_object().unwrap() {
            line[k] = v.clone();
        }
        line.to_string()
    }
    #[test]
    fn a_file_becomes_the_talk_between_the_person_and_the_agent() {
        let end = json!({"message":{"content":[{"type":"text","text":"Listo: Papaya"}],"stop_reason":"end_turn"}});
        let answer = [
            r#"![{"sessionId":"s2","status":"busy"},{"sessionId":"s3","state":"blocked"},{"sessionId":"s1","state":"done"}]"#.into(),
            "%3-10-20".into(),
            "#s1 900".into(),
            r#"{"type":"ai-title","aiTitle":"Portada"}"#.into(),
            r#"{"type":"custom-title","customTitle":"Ajustar portada"}"#.into(),
            r#"{"type":"ai-title","aiTitle":"Otra"}"#.into(),
            line("user", "u1", "Cambia el Mango", json!({})),
            line("user", "u2", "Nota interna", json!({"isMeta":true})),
            line("user", "u3", "Resumen", json!({"isCompactSummary":true})),
            line("user", "u4", "Aviso", json!({"promptSource":"system"})),
            line("assistant", "a0", "Subagente", json!({"isSidechain":true})),
            "{broken".into(),
            line("assistant", "a1", "", end),
            "#s2 10".into(),
            line("user", "u1", "Sigue", json!({"entrypoint":"t3-code"})),
            "#s3 10".into(),
            line("user", "u1", "Publica", json!({})),
            "#s4 10".into(),
            line("user", "u1", "Automático", json!({"entrypoint":"sdk-cli"})),
            "#s5 0".into(),
            String::new(),
        ]
        .join("\n");
        let now = "2026-01-01T11:00:00Z".parse::<jiff::Timestamp>().unwrap();
        let (all, codex) = parse(answer.as_bytes(), |_| None, now.as_millisecond()).unwrap();
        assert_eq!(codex, "3-10-20");
        let states: Vec<_> = all
            .iter()
            .map(|f| (f.mark.state, f.mark.shown, f.mark.open))
            .collect();
        assert_eq!(
            states,
            [
                (Next::Person, true, false),
                (Next::Agent, true, true),
                (Next::Person, true, true),
                (Next::Nobody, false, false),
                (Next::Nobody, false, false),
            ]
        );
        let s1 = &all[0];
        assert_eq!(
            (s1.mark.read, s1.mark.title.as_str()),
            (900, "Ajustar portada")
        );
        assert_eq!(s1.mark.dir, "/work/tienda-web");
        let talk: Vec<_> = s1
            .said
            .iter()
            .map(|s| (s.id.as_str(), s.mine, s.text.as_str()))
            .collect();
        assert_eq!(
            talk,
            [
                ("s1/u1", true, "Cambia el Mango"),
                ("s1/a1", false, "Listo: Papaya")
            ]
        );
        // Without a name, the first message names it.
        assert_eq!(all[1].mark.title, "Sigue");
        assert!(all[2].mark.asks.is_some());
        assert!(all[3].said.is_empty());
        assert!(parse(b"Last login: today\n", |_| None, 0).is_err());
    }
}
