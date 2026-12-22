// SPDX-License-Identifier: GPL-3.0-or-later
//! Codex, through `codex app-server`, the interface it offers to other programs. Only the calls
//! that list and read are used: none of them loads a session or starts a turn.
use super::*;
use std::time::Duration;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
};

/// Turns in one page. A page has everything the agent did, so it can be large.
const PAGE: usize = 8;
const PAGES: usize = 50;
const LARGEST: u64 = 96 * 1024 * 1024;
/// Another program's turn in progress looks interrupted and without an end. After this long
/// without a sign of life, it is.
const ALIVE: i64 = 10 * 60_000;

pub(super) async fn read(machine: &Machine, before: &Seen, now: i64) -> Result<Vec<Found>> {
    tokio::time::timeout(Duration::from_secs(50), sessions(machine, before, now))
        .await
        .map_err(|_| "network")?
}
async fn sessions(machine: &Machine, before: &Seen, now: i64) -> Result<Vec<Found>> {
    let mut codex = Server::open(machine).await?;
    // Without a filter it leaves out subagents and the sessions of scripts.
    let list = codex
        .ask(
            "thread/list",
            json!({"limit": 100, "sortKey": "updated_at"}),
        )
        .await?;
    let mut all = vec![];
    for thread in list["data"].as_array().ok_or("format")? {
        let updated = thread["updatedAt"].as_i64().unwrap_or(0) * 1000;
        let Some(id) = thread["id"].as_str().filter(|id| plain(id)) else {
            continue;
        };
        if updated < now - KEPT || thread["parentThreadId"].is_string() {
            continue;
        }
        let old = before.get(machine, Agent::Codex, id);
        let mut found = Found {
            agent: Agent::Codex,
            session: id.into(),
            mark: old.cloned().unwrap_or_default(),
            said: vec![],
        };
        let mark = &mut found.mark;
        let text = |key: &str| thread[key].as_str().unwrap_or("").trim();
        mark.app = text("originator").into();
        mark.dir = text("cwd").into();
        if !text("name").is_empty() {
            mark.title = cut(text("name"), 120);
            mark.named = true;
        }
        let works = old.is_some_and(|m| m.state == Next::Agent);
        if mark.read == updated as u64 && !works {
            all.push(found);
            continue;
        }
        let turns = codex.turns(id, &mark.turn).await?;
        mark.read = updated as u64;
        let mut busy = false;
        if let Some(turn) = turns.last() {
            mark.turn = turn["id"].as_str().unwrap_or("").into();
            busy = match turn["status"].as_str() {
                Some("inProgress") => true,
                Some("interrupted") => turn["completedAt"].is_null() && updated > now - ALIVE,
                _ => false,
            };
            mark.ended = matches!(turn["status"].as_str(), Some("completed" | "failed"));
        }
        found.said = turns.iter().flat_map(|turn| said(id, turn)).collect();
        if let Some(last) = found.said.last() {
            found.mark.last = last.at;
            found.mark.shown = true;
        }
        // The last turn is read again each time: only what the inbox lacks is news.
        let known = old.map_or(i64::MIN, |m| m.last);
        found.said.retain(|s| s.at > known);
        found.settle(old, busy, false, now);
        all.push(found);
    }
    Ok(all)
}
fn said(thread: &str, turn: &Value) -> Vec<Said> {
    let id = turn["id"].as_str().unwrap_or("turn");
    let start = turn["startedAt"].as_i64().unwrap_or(0) * 1000;
    let items = turn["items"].as_array().into_iter().flatten();
    items
        .enumerate()
        .filter_map(|(n, item)| {
            let (mine, text) = match item["type"].as_str()? {
                "userMessage" => {
                    let parts = item["content"].as_array()?.iter();
                    let parts: Vec<_> = parts.filter_map(|p| p["text"].as_str()).collect();
                    (true, written(&parts.join("\n")))
                }
                "agentMessage" => (false, cut(item["text"].as_str()?.trim(), LONGEST)),
                _ => return None,
            };
            let at = item["startedAtMs"].as_i64().unwrap_or(start + n as i64);
            (!text.is_empty()).then(|| Said {
                id: format!("{thread}/{id}/{}", item["id"].as_str().unwrap_or("item")),
                mine,
                text,
                at,
                sent: None,
            })
        })
        .collect()
}

struct Server {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    serial: u64,
    /// It ends with this value.
    _child: Child,
}
impl Server {
    async fn open(machine: &Machine) -> Result<Self> {
        let mut child = machine
            .command("codex app-server")
            .spawn()
            .map_err(|_| "machine")?;
        let mut server = Self {
            input: child.stdin.take().ok_or("machine")?,
            output: BufReader::new(child.stdout.take().ok_or("machine")?),
            serial: 0,
            _child: child,
        };
        let me = json!({"name": "sielio_inbox", "title": "Sielio Inbox", "version": env!("CARGO_PKG_VERSION")});
        server.ask("initialize", json!({"clientInfo": me})).await?;
        server.write(&json!({"method": "initialized"})).await?;
        Ok(server)
    }
    async fn write(&mut self, message: &Value) -> Result<()> {
        let line = format!("{message}\n");
        self.input
            .write_all(line.as_bytes())
            .await
            .map_err(|_| "network")
    }
    async fn ask(&mut self, method: &str, params: Value) -> Result<Value> {
        self.serial += 1;
        self.write(&json!({"id": self.serial, "method": method, "params": params}))
            .await?;
        loop {
            let mut line = vec![];
            let mut output = (&mut self.output).take(LARGEST);
            let size = output.read_until(b'\n', &mut line).await;
            if size.map_err(|_| "network")? == 0 {
                return Err("network");
            }
            // It also tells news of its own, which have no id.
            let mut answer: Value = serde_json::from_slice(&line).map_err(|_| "format")?;
            if answer["id"] == self.serial && answer["method"].is_null() {
                return match answer["result"].take() {
                    Value::Null => Err("format"),
                    result => Ok(result),
                };
            }
        }
    }
    /// The turns from `known` on, oldest first. All of them when it is not there.
    async fn turns(&mut self, thread: &str, known: &str) -> Result<Vec<Value>> {
        let mut turns = vec![];
        let mut cursor = Value::Null;
        'pages: for _ in 0..PAGES {
            // Newest first, and only the last one when there is something to compare with.
            let limit = if turns.is_empty() && !known.is_empty() {
                2
            } else {
                PAGE
            };
            let query =
                json!({"threadId": thread, "limit": limit, "itemsView": "full", "cursor": cursor});
            let mut page = self.ask("thread/turns/list", query).await?;
            cursor = page["nextCursor"].take();
            let Value::Array(list) = page["data"].take() else {
                return Err("format");
            };
            for turn in list {
                let last = turn["id"] == known;
                turns.push(turn);
                if last {
                    break 'pages;
                }
            }
            if cursor.is_null() {
                break;
            }
        }
        turns.reverse();
        Ok(turns)
    }
}
