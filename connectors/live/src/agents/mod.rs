// SPDX-License-Identifier: GPL-3.0-or-later
//! The sessions of Claude Code and Codex, whatever app opened them, on this computer and on the
//! ones the person enters with SSH.
//!
//! Codex tells its sessions through its app server. Claude Code tells which ones are open and how
//! they go, but the text is only in its files (D7). Reading never writes nor starts a turn. A
//! message of the person is handed over in `reply`, always through the program of the session.
use super::*;
use serde::Serialize;
use std::collections::BTreeMap;

mod claude;
mod codex;
mod machine;
mod reply;
pub use machine::Machine;
use machine::{quoted, with_paths};
pub(super) use reply::send;

const DAY: i64 = 86_400_000;
/// Without news for this long, a session leaves the inbox. `claude.pl` counts the same week.
const KEPT: i64 = 7 * DAY;
/// What ended longer ago than this when Inbox reads it for the first time does not call: a new
/// connection must not light every lamp.
const FRESH: i64 = 2 * 3_600_000;
/// Characters kept from one message.
const LONGEST: usize = 20_000;
/// An agent may take this long to show that it began the turn it was sent.
const BEGINS: i64 = 60_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Agent {
    Claude,
    Codex,
}
impl Agent {
    fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }
}

/// An app that shows its own sessions.
pub struct App {
    pub name: &'static str,
    pub bundle: &'static str,
}
/// What can be done with a session besides reading it.
pub struct Session {
    pub app: Option<App>,
    /// The program that goes on with it in a terminal. Only for sessions that began in one, and
    /// never while it is open somewhere else: two programs must not write in the same session.
    pub resume: Option<(String, Vec<String>)>,
    /// It takes messages from Inbox.
    pub reply: bool,
}

/// What the inbox was last told about a session, and where reading it goes on.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Mark {
    /// Claude Code: bytes of its file. Codex: when the session changed.
    read: u64,
    /// Codex: the last turn read. It may still grow.
    #[serde(default)]
    turn: String,
    title: String,
    /// The title is the session's own name, not the start of its first message.
    named: bool,
    dir: String,
    /// The program that wrote last, in its own words.
    app: String,
    state: Next,
    /// When the last message was written, and whether it ended its turn.
    last: i64,
    ended: bool,
    /// The id of the note that says the agent asks something.
    #[serde(default)]
    asks: Option<String>,
    /// A program has it open now.
    #[serde(default)]
    open: bool,
    /// It runs in the background, so entering it does not make a second writer.
    #[serde(default)]
    back: bool,
    /// What Inbox sent and the session has not told back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sent: Vec<Sent>,
    /// The inbox has it. A session started by a script, or still empty, is known but not shown.
    shown: bool,
}
/// A message on its way to a session, under the id it has in the outbox.
#[derive(Clone, Serialize, Deserialize)]
struct Sent {
    id: String,
    text: String,
    at: i64,
}
/// Who has the next move.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Next {
    Person,
    Agent,
    #[default]
    Nobody,
}
impl Next {
    fn told(self) -> AgentState {
        match self {
            Self::Person => AgentState::Waiting,
            Self::Agent => AgentState::Working,
            Self::Nobody => AgentState::Ended,
        }
    }
}
/// A message of a session.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    id: String,
    mine: bool,
    text: String,
    at: i64,
    /// It left from Inbox under this id.
    sent: Option<String>,
}
/// What reading a session gave.
struct Found {
    agent: Agent,
    session: String,
    mark: Mark,
    said: Vec<Said>,
}
impl Found {
    /// Decides who has the next move. `works` and `asks` come from the program that runs it.
    fn settle(&mut self, before: Option<&Mark>, works: bool, asks: bool, now: i64) {
        let news = !self.said.is_empty();
        let words = |text: &str| {
            text.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        for said in self.said.iter_mut().filter(|s| s.mine) {
            let same = |s: &Sent| words(&written(&s.text)) == words(&said.text);
            if let Some(at) = self.mark.sent.iter().position(same) {
                said.sent = Some(self.mark.sent.remove(at).id);
            }
        }
        let begins = self.mark.sent.iter().any(|s| s.at > now - BEGINS);
        self.mark.state = if asks {
            Next::Person
        } else if works || begins {
            Next::Agent
        } else if !self.mark.ended {
            // The person stopped it, or its program did not finish.
            Next::Nobody
        } else {
            match before.filter(|old| old.shown) {
                Some(old) if !news => match old.state {
                    Next::Nobody => Next::Nobody,
                    _ => Next::Person,
                },
                None if self.mark.last < now - FRESH => Next::Nobody,
                _ => Next::Person,
            }
        };
        self.mark.asks = asks.then(|| {
            before
                .and_then(|old| old.asks.clone())
                .unwrap_or_else(|| format!("{}/asks-{now}", self.session))
        });
        if self.mark.title.is_empty()
            && let Some(first) = self.said.iter().find(|s| s.mine)
        {
            self.mark.title = headline(&first.text);
        }
    }
    fn tell(self, machine: &Machine, before: Option<&Mark>, now: i64) -> Vec<Event> {
        let Self {
            agent,
            session,
            mark,
            said,
        } = self;
        let same = |old: &Mark| {
            old.shown
                && (&old.title, &old.dir, old.state, &old.asks)
                    == (&mark.title, &mark.dir, mark.state, &mark.asks)
        };
        if !mark.shown || (said.is_empty() && before.is_some_and(same)) {
            return vec![];
        }
        let id = key(machine, agent, &session);
        let mut events = vec![
            Event::IdentityUpsert(IdentityUpsert {
                identity_id: agent.id().into(),
                name: agent.name().into(),
                address: None,
                contact: Some(true),
                is_me: None,
            }),
            Event::ConversationUpsert(ConversationUpsert {
                counterpart: Some(agent.id().into()),
                archived: Some(false),
                agent_state: Some(mark.state.told()),
                ..describe(
                    &id,
                    ConversationKind::AgentSession,
                    &title(machine, agent, &mark),
                )
            }),
        ];
        let write = |s: Said| {
            let author = if s.mine { "me" } else { agent.id() };
            let mut message = upsert(&id, &s.id, author, &s.text, &rfc3339(s.at));
            message.from_me = s.mine;
            message.client_id = s.sent;
            if !s.mine {
                message.author_name = Some(agent.name().into());
            }
            Event::MessageUpsert(message)
        };
        events.extend(said.into_iter().map(write));
        // The note about a question goes away with the question.
        let old = before.and_then(|b| b.asks.clone());
        if old != mark.asks {
            events.extend(old.map(|note| {
                Event::MessageDelete(MessageDelete {
                    conversation_id: id.clone(),
                    remote_id: note,
                })
            }));
            events.extend(mark.asks.clone().map(|note| {
                write(Said {
                    id: note,
                    mine: false,
                    text:
                        "Necesita tu respuesta o un permiso. / Needs your answer or a permission."
                            .into(),
                    at: now,
                    sent: None,
                })
            }));
        }
        events
    }
}
fn key(machine: &Machine, agent: Agent, session: &str) -> String {
    format!("{}/{}/{session}", machine.name(), agent.id())
}
/// "session · project", and the computer when it is another one.
fn title(machine: &Machine, agent: Agent, mark: &Mark) -> String {
    let name = match mark.title.as_str() {
        "" => agent.name(),
        title => title,
    };
    let place = mark.dir.trim_end_matches('/').rsplit('/').next();
    match (place.unwrap_or_default(), machine.here()) {
        ("", true) => name.into(),
        ("", false) => format!("{name} · {}", machine.name()),
        (place, true) => format!("{name} · {place}"),
        (place, false) => format!("{name} · {place} ({})", machine.name()),
    }
}
fn headline(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    cut(&line, 60)
}
fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}
fn rfc3339(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .unwrap_or_default()
        .to_string()
}
/// An id that is safe as part of a longer one and as a word of a command.
fn plain(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
/// What the person wrote, without what their apps add around it.
fn written(text: &str) -> String {
    const ADDED: [&str; 9] = [
        "system-reminder",
        "t3_context",
        "local-command-caveat",
        "local-command-stdout",
        "command-name",
        "command-message",
        "command-args",
        "task-notification",
        "environment_context",
    ];
    // T3 Code says it before a message that came through its command.
    let own = text
        .trim_start()
        .strip_prefix("[T3 Code: this message came through")
        .and_then(|rest| rest.split_once(']'));
    let mut text = own.map_or(text, |(_, rest)| rest).to_owned();
    for tag in ADDED {
        while let Some(start) = text.find(&format!("<{tag}")) {
            let close = format!("</{tag}>");
            let end = text[start..]
                .find(&close)
                .map_or(text.len(), |at| start + at + close.len());
            text.replace_range(start..end, "");
        }
    }
    let kept: Vec<_> = text
        .lines()
        .filter(|l| !l.starts_with("[Image: source:") && !l.starts_with("[Attached image"))
        .collect();
    cut(kept.join("\n").trim(), LONGEST)
}

/// Everything the inbox was told. It is the sync cursor, so it is saved with the messages: what
/// changed while Inbox was closed is still noticed.
#[derive(Default, Serialize, Deserialize)]
pub struct Seen {
    sessions: BTreeMap<String, Mark>,
    /// For each computer, whether anything changed in Codex.
    codex: BTreeMap<String, String>,
}
impl Seen {
    pub fn parse(cursor: Option<&str>) -> Self {
        cursor
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default()
    }
    /// The known sessions of an agent in a computer.
    fn of(&self, machine: &Machine, agent: Agent) -> impl Iterator<Item = (&str, &Mark)> {
        let prefix = key(machine, agent, "");
        self.sessions
            .iter()
            .filter_map(move |(id, mark)| Some((id.strip_prefix(&prefix)?, mark)))
    }
    fn get(&self, machine: &Machine, agent: Agent, session: &str) -> Option<&Mark> {
        self.sessions.get(&key(machine, agent, session))
    }
    /// Sessions this cursor knew and `now` does not: a week without news, deleted, archived, or
    /// in a computer that is no longer read.
    pub fn gone(&self, now: &Self) -> Vec<Event> {
        self.sessions
            .iter()
            .filter(|(id, mark)| mark.shown && !now.sessions.contains_key(*id))
            .map(|(id, mark)| {
                Event::ConversationUpsert(ConversationUpsert {
                    archived: Some(true),
                    ..describe(id, ConversationKind::AgentSession, &mark.title)
                })
            })
            .collect()
    }
    /// What can be done with a conversation, by its id at the source.
    pub fn session(&self, conversation: &str) -> Option<Session> {
        let mark = self.sessions.get(conversation)?;
        let (machine, agent, id) = place(conversation)?;
        let app = |name, bundle| Some(App { name, bundle });
        let app = match mark.app.as_str() {
            "t3-code" | "T3 Code" => app("T3 Code", "com.t3tools.t3code"),
            "claude-desktop" => app("Claude", "com.anthropic.claudefordesktop"),
            "Codex Desktop" => app("ChatGPT", "com.openai.codex"),
            _ => None,
        };
        let terminal = matches!(mark.app.as_str(), "cli" | "codex-tui" | "codex_cli_rs");
        let idle = mark.back || (!mark.open && mark.state != Next::Agent);
        let resume = (terminal && idle && plain(id) && !mark.dir.contains(char::is_control))
            .then(|| {
                let program = match agent {
                    "claude" => format!("claude --resume {id}"),
                    "codex" => format!("codex resume {id}"),
                    _ => return None,
                };
                let line = format!("cd {} && {}", quoted(&mark.dir), with_paths(&program));
                Some(machine.shell(&line, true))
            })
            .flatten();
        let reply = reply::way(agent, mark).is_some();
        Some(Session { app, resume, reply })
    }
    /// The session works from now on, on a message that is about to leave.
    pub fn sending(&mut self, conversation: &str, id: &str, text: &str) -> Vec<Event> {
        self.moved(conversation, |mark| {
            mark.sent.retain(|s| s.id != id);
            mark.sent.push(Sent {
                id: id.into(),
                text: text.into(),
                at: jiff::Timestamp::now().as_millisecond(),
            });
            mark.state = Next::Agent;
        })
    }
    /// The message did not leave: the session is as `before`, unless it told something meanwhile.
    pub fn unsent(&mut self, conversation: &str, id: &str, before: &Self) -> Vec<Event> {
        let state = before.sessions.get(conversation).map(|m| m.state);
        self.moved(conversation, |mark| {
            let waited = mark.sent.iter().any(|s| s.id == id);
            mark.sent.retain(|s| s.id != id);
            if let Some(state) = state.filter(|_| waited && mark.state == Next::Agent) {
                mark.state = state;
            }
        })
    }
    fn moved(&mut self, conversation: &str, change: impl FnOnce(&mut Mark)) -> Vec<Event> {
        let (Some((machine, agent, _)), Some(mark)) =
            (place(conversation), self.sessions.get_mut(conversation))
        else {
            return vec![];
        };
        let agent = match agent {
            "codex" => Agent::Codex,
            _ => Agent::Claude,
        };
        let old = mark.state;
        change(mark);
        if mark.state == old {
            return vec![];
        }
        let title = title(&machine, agent, mark);
        vec![Event::ConversationUpsert(ConversationUpsert {
            agent_state: Some(mark.state.told()),
            ..describe(conversation, ConversationKind::AgentSession, &title)
        })]
    }
    pub fn cursor(&self) -> Result<String> {
        serde_json::to_string(self).map_err(|_| "format")
    }
}
/// The computer, the agent and the session of a conversation.
fn place(conversation: &str) -> Option<(Machine, &str, &str)> {
    let mut parts = conversation.splitn(3, '/');
    let machine = Machine::list(parts.next()?).ok()?.pop()?;
    Some((machine, parts.next()?, parts.next()?))
}

/// Reads what changed since `before` in every computer. One that does not answer keeps what was
/// known of it and does not stop the others.
pub(super) async fn read(target: &str, before: Option<&str>) -> Result<Batch> {
    let machines = Machine::list(target)?;
    let since = before.map(str::to_owned);
    let before = Arc::new(Seen::parse(before));
    let now = jiff::Timestamp::now().as_millisecond();
    let mut reads = tokio::task::JoinSet::new();
    for machine in machines.clone() {
        let before = before.clone();
        reads.spawn(async move {
            let found = visit(&machine, &before, now).await;
            (machine, found)
        });
    }
    let mut seen = Seen::default();
    let mut events = vec![];
    let mut late = false;
    while let Some(read) = reads.join_next().await {
        let (machine, visit) = read.map_err(|_| "format")?;
        for found in visit.found {
            let old = before.get(&machine, found.agent, &found.session);
            let id = key(&machine, found.agent, &found.session);
            seen.sessions.insert(id, found.mark.clone());
            events.extend(found.tell(&machine, old, now));
        }
        seen.codex.insert(machine.name().into(), visit.codex);
        for agent in visit.late {
            late = true;
            for (session, mark) in before.of(&machine, agent) {
                let id = key(&machine, agent, session);
                seen.sessions.entry(id).or_insert_with(|| mark.clone());
            }
        }
    }
    events.extend(before.gone(&seen));
    Ok(Batch {
        events,
        who: Some("agents".into()),
        cursor: Some(seen.cursor()?),
        since,
        late,
    })
}
#[derive(Default)]
struct Visit {
    found: Vec<Found>,
    codex: String,
    /// The agents that could not be read.
    late: Vec<Agent>,
}
async fn visit(machine: &Machine, before: &Seen, now: i64) -> Visit {
    let known = before
        .codex
        .get(machine.name())
        .cloned()
        .unwrap_or_default();
    let Ok((found, stamp)) = claude::read(machine, before, now).await else {
        return Visit {
            codex: known,
            late: vec![Agent::Claude, Agent::Codex],
            ..Visit::default()
        };
    };
    let mut visit = Visit {
        found,
        codex: stamp,
        late: vec![],
    };
    let sessions = || before.of(machine, Agent::Codex);
    let quiet = visit.codex == known && !sessions().any(|(_, m)| m.state == Next::Agent);
    if visit.codex.is_empty() {
        // Codex never worked here this week.
    } else if quiet {
        let recent = |(_, mark): &(&str, &Mark)| mark.last > now - KEPT;
        visit
            .found
            .extend(sessions().filter(recent).map(|(id, m)| Found {
                agent: Agent::Codex,
                session: id.into(),
                mark: m.clone(),
                said: vec![],
            }));
    } else {
        match codex::read(machine, before, now).await {
            Ok(found) => visit.found.extend(found),
            Err(_) => {
                visit.codex = known;
                visit.late.push(Agent::Codex);
            }
        }
    }
    visit
}

#[cfg(test)]
mod tests {
    use super::*;
    fn found(mark: Mark, said: Vec<Said>) -> Found {
        Found {
            agent: Agent::Codex,
            session: "s1".into(),
            mark,
            said,
        }
    }
    #[test]
    fn a_session_says_who_has_the_next_move() {
        let now = 100 * DAY;
        let answer = |at| Said {
            id: "m".into(),
            mine: false,
            text: "Papaya".into(),
            at,
            sent: None,
        };
        let ended = |last| Mark {
            last,
            ended: true,
            ..Mark::default()
        };
        let next = |mark: Mark, said, before: Option<&Mark>, works, asks| {
            let mut found = found(mark, said);
            found.settle(before, works, asks, now);
            found.mark
        };
        let fresh = next(ended(now - 5), vec![answer(now - 5)], None, false, false);
        assert_eq!(fresh.state, Next::Person);
        // It ended hours before Inbox was connected: it is listed, and its lamp stays off.
        let old = next(ended(now - 2 * FRESH), vec![answer(0)], None, false, false);
        assert_eq!(old.state, Next::Nobody);
        let still = next(old.clone(), vec![], Some(&old), false, false);
        assert_eq!(still.state, Next::Nobody);
        let again = next(ended(now), vec![answer(now)], Some(&old), false, false);
        assert_eq!(again.state, Next::Person);
        let works = next(ended(now), vec![], Some(&fresh), true, false);
        assert_eq!(works.state, Next::Agent);
        assert_eq!(
            next(ended(now), vec![], Some(&works), false, false).state,
            Next::Person
        );
        // Stopped in the middle: nobody waits.
        assert_eq!(
            next(Mark::default(), vec![], Some(&works), false, false).state,
            Next::Nobody
        );
        // A question keeps one note while it lasts.
        let asks = next(ended(now), vec![], Some(&works), true, true);
        assert_eq!(asks.state, Next::Person);
        assert_eq!(
            next(ended(now), vec![], Some(&asks), true, true).asks,
            asks.asks
        );
        assert!(
            next(ended(now), vec![], Some(&asks), true, false)
                .asks
                .is_none()
        );
    }
    #[test]
    fn a_title_says_the_session_the_project_and_another_computer() {
        let all = Machine::list("studio").unwrap();
        let mut mark = Mark {
            title: "Ajustar portada".into(),
            dir: "/Users/me/tienda-web/".into(),
            ..Mark::default()
        };
        let say = |m: usize, mark: &Mark| title(&all[m], Agent::Claude, mark);
        assert_eq!(say(0, &mark), "Ajustar portada · tienda-web");
        assert_eq!(say(1, &mark), "Ajustar portada · tienda-web (studio)");
        mark.dir.clear();
        mark.title.clear();
        assert_eq!(say(0, &mark), "Claude Code");
        assert_eq!(headline(&"mango ".repeat(40)).chars().count(), 60);
    }
    #[test]
    fn only_what_the_person_wrote_is_kept() {
        let text = "Hola\n<system-reminder>\nsecreto\n</system-reminder>\n[Image: source: /tmp/a.png]\nPapaya <b>\n<t3_context version=\"1\">x";
        assert_eq!(written(text), "Hola\n\nPapaya <b>");
        assert_eq!(written("<command-name>/compact</command-name>"), "");
    }
    #[test]
    fn a_session_opens_where_it_began_and_never_twice() {
        let mark = |app: &str| Mark {
            app: app.into(),
            dir: "/tmp/it's here".into(),
            shown: true,
            ..Mark::default()
        };
        let with = |id: &str, mark: Mark| {
            let sessions = BTreeMap::from([(id.to_owned(), mark)]);
            Seen {
                sessions,
                ..Seen::default()
            }
            .session(id)
            .unwrap()
        };
        for (app, name) in [("t3-code", "T3 Code"), ("Codex Desktop", "ChatGPT")] {
            let session = with("local/claude/s1", mark(app));
            assert_eq!(session.app.unwrap().name, name);
            assert!(session.resume.is_none());
        }
        let session = with("local/claude/s1", mark("cli"));
        assert!(session.app.is_none());
        let (program, args) = session.resume.unwrap();
        assert_eq!((program.as_str(), args[0].as_str()), ("/bin/sh", "-c"));
        assert!(args[1].starts_with(r"cd '/tmp/it'\''s here' && exec env PATH="));
        assert!(args[1].ends_with("claude --resume s1"));
        let (program, args) = with("studio/codex/s1", mark("codex-tui")).resume.unwrap();
        assert!(program.ends_with("ssh") && args.contains(&"studio".to_owned()));
        assert!(args.last().unwrap().ends_with("codex resume s1"));
        let open = Mark {
            open: true,
            ..mark("cli")
        };
        assert!(with("local/claude/s1", open).resume.is_none());
        let works = Mark {
            state: Next::Agent,
            ..mark("codex-tui")
        };
        assert!(with("local/codex/s1", works).resume.is_none());
        for id in [
            "local/claude/$(id)",
            "local/claude/--help",
            "local/other/s1",
        ] {
            assert!(with(id, mark("cli")).resume.is_none(), "{id}");
        }
    }
}
