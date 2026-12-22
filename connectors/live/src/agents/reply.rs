// SPDX-License-Identifier: GPL-3.0-or-later
//! Hands a message of the person to a session. Only the program of the session writes in it: T3
//! Code for the ones it runs, and Claude Code or Codex for the ones that began in a terminal.
use super::*;
use std::io::Write as _;

const SCRIPT: &[u8] = include_bytes!("reply.pl");
/// The core waits 30 seconds, and the script gives up before.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(27);

/// Who takes the messages of a session, or nobody when it is open in another program.
pub(super) fn way(agent: &str, mark: &Mark) -> Option<&'static str> {
    match (agent, mark.app.as_str()) {
        ("claude" | "codex", "t3-code" | "T3 Code") => Some("t3"),
        ("claude", "cli") if mark.back || !mark.open => Some("claude"),
        ("codex", "codex-tui" | "codex_cli_rs") => Some("codex"),
        _ => None,
    }
}
fn no(why: &str) -> RpcError {
    RpcError::new(codes::REJECTED, why)
}

pub async fn send(seen: &Seen, conversation: &str, text: &str) -> RpcResult<()> {
    let mark = seen.sessions.get(conversation).ok_or_else(|| no("gone"))?;
    let (machine, agent, id) = place(conversation).ok_or_else(|| no("gone"))?;
    let way = way(agent, mark).ok_or_else(|| no("open"))?;
    if !plain(id) || mark.dir.contains(char::is_control) {
        return Err(no("folder"));
    }
    let mut input = SCRIPT.to_vec();
    write!(
        input,
        "{way} {id}\n{}\n{}",
        mark.dir,
        text.replace('\0', "")
    )
    .map_err(|_| no("program"))?;
    let answer = match tokio::time::timeout(LIMIT, machine.talk("perl -", &input)).await {
        Ok(Ok((answer, _))) => answer,
        Ok(Err(why)) => return Err(no(why)),
        Err(_) => return Err(RpcError::outcome_unknown("network")),
    };
    verdict(&String::from_utf8_lossy(&answer))
}
fn verdict(answer: &str) -> RpcResult<()> {
    let mut left = false;
    for line in answer.lines() {
        match line.split_once(' ') {
            None if line == "ok" => return Ok(()),
            None if line == "go" => left = true,
            Some(("no", why)) => return Err(no(why)),
            _ => {}
        }
    }
    // Without "go" the message never came near the session.
    Err(if left {
        RpcError::outcome_unknown("network")
    } else {
        no("machine")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_clear_answer_says_whether_it_arrived() {
        let code = |answer| verdict(answer).map_err(|e| (e.code, e.message));
        assert_eq!(code("Last login: today\ngo\nok\n"), Ok(()));
        assert_eq!(code("go\nno open\n"), Err((codes::REJECTED, "open".into())));
        assert_eq!(code("go\n").unwrap_err().0, codes::OUTCOME_UNKNOWN);
        assert_eq!(code(""), Err((codes::REJECTED, "machine".into())));
    }
}
