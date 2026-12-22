// SPDX-License-Identifier: GPL-3.0-or-later

//! Where each conversation goes, and why (plan, section 2).
//!
//! Fixed rules, no AI:
//!
//! - *Te necesitan*: direct messages without an answer, mentions, threads the
//!   person follows or took part in, and mail to the person from someone they
//!   wrote to before.
//! - *Agentes*: pending approvals first, then sessions that finished their
//!   turn and wait for an answer.
//! - *Lo demás*: newsletters, channels without a mention and groups. Someone
//!   new who writes only to the person goes first, marked as new.
//!
//! A rule of the person (by person, channel or domain) wins over all of this,
//! except that a pending approval always stays in *Agentes*.

use std::cmp::Reverse;
use std::collections::HashMap;

use acoro_protocol::AgentState;
use acoro_store::{
    AccountRecord, ApprovalRecord, ConversationFacts, IdentityRecord, OutboxStatus, RuleMatch,
    RuleRecord, RuleTarget, TriageStatus,
};

use crate::time::rfc3339;
use crate::view::{
    ApprovalStatus, ApprovalView, ConnectionStatus, ConversationRow, Group, GroupKind, Lamp,
    Moment, OutboxState, Reason, Snapshot, SourceKind, SourceLine, TriageState,
};

/// Most rows shown in *Lo demás*; the newest stay.
pub(crate) const REST_LIMIT: usize = 100;

/// Characters of a preview.
const PREVIEW_CHARS: usize = 140;

/// Where a conversation goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) group: GroupKind,
    pub(crate) reason: Reason,
    /// Someone waits for the person.
    pub(crate) lit: bool,
    /// Someone new wrote only to the person.
    pub(crate) is_new: bool,
}

impl Placement {
    fn new(group: GroupKind, reason: Reason, lit: bool) -> Placement {
        Placement {
            group,
            reason,
            lit,
            is_new: false,
        }
    }

    fn new_person() -> Placement {
        Placement {
            group: GroupKind::Rest,
            reason: Reason::NewPerson,
            lit: false,
            is_new: true,
        }
    }
}

/// Places one conversation.
pub(crate) fn place(facts: &ConversationFacts, rules: &[RuleRecord]) -> Placement {
    let mut placement = if facts.pending_approval.is_some() {
        Placement::new(GroupKind::Agents, Reason::ApprovalPending, true)
    } else {
        by_rule(facts, rules).unwrap_or_else(|| natural(facts))
    };
    if facts.conversation.muted {
        placement.lit = false;
    }
    placement
}

/// The newest message is someone else's, or an answer that did not leave: it waits for one.
fn awaiting_me(facts: &ConversationFacts) -> bool {
    let failed = facts.outbox == Some(OutboxStatus::Failed);
    facts
        .last
        .as_ref()
        .is_some_and(|message| !message.from_me || (failed && message.remote_id.is_none()))
}

/// Not a contact and never written to.
fn is_new_person(identity: Option<&IdentityRecord>) -> bool {
    identity.is_some_and(|identity| {
        !identity.is_me && !identity.contact && identity.written_to_at.is_none()
    })
}

fn natural(facts: &ConversationFacts) -> Placement {
    use GroupKind::{Agents, NeedsYou, Rest};
    let mention = facts.mention_pending;
    match facts.conversation.kind.as_str() {
        "agentSession" | "modelChat" => {
            let turn_ended = matches!(
                facts.conversation.agent_state.as_deref(),
                None | Some("waiting")
            );
            Placement::new(
                Agents,
                Reason::AgentWaiting,
                turn_ended && awaiting_me(facts),
            )
        }
        "direct" => {
            let other = facts
                .counterpart
                .as_ref()
                .or(facts.last_incoming_author.as_ref());
            if facts.my_last_at.is_none() && is_new_person(other) {
                Placement::new_person()
            } else {
                Placement::new(NeedsYou, Reason::DirectMessage, awaiting_me(facts))
            }
        }
        "channel" if mention => Placement::new(NeedsYou, Reason::Mention, true),
        "channel" => Placement::new(Rest, Reason::ChannelNoMention, false),
        "thread" if mention => Placement::new(NeedsYou, Reason::Mention, true),
        "thread" if facts.conversation.following || facts.my_last_at.is_some() => {
            Placement::new(NeedsYou, Reason::ThreadYouFollow, awaiting_me(facts))
        }
        "thread" => Placement::new(Rest, Reason::ChannelNoMention, false),
        "mail" => mail(facts),
        _ if mention => Placement::new(NeedsYou, Reason::Mention, true),
        _ => Placement::new(Rest, Reason::Group, false),
    }
}

fn mail(facts: &ConversationFacts) -> Placement {
    use GroupKind::{NeedsYou, Rest};
    let Some(last) = &facts.last_incoming else {
        // Only the person's own mail.
        return Placement::new(Rest, Reason::MailToYou, false);
    };
    if last.bulk {
        return Placement::new(Rest, Reason::Newsletter, false);
    }
    let sender = facts.last_incoming_author.as_ref();
    let written_to = sender.is_some_and(|sender| sender.written_to_at.is_some());
    if last.to_me && written_to {
        return Placement::new(NeedsYou, Reason::MailToYou, awaiting_me(facts));
    }
    let only_to_me = last.to_me && last.recipient_count.is_none_or(|count| count <= 1);
    if only_to_me && facts.my_last_at.is_none() && is_new_person(sender) {
        return Placement::new_person();
    }
    if last.to_me {
        Placement::new(Rest, Reason::MailToYou, false)
    } else {
        Placement::new(Rest, Reason::Group, false)
    }
}

fn by_rule(facts: &ConversationFacts, rules: &[RuleRecord]) -> Option<Placement> {
    let people = [
        facts.last_incoming_author.as_ref(),
        facts.counterpart.as_ref(),
    ];
    let matches = |rule: &RuleRecord| match rule.match_kind {
        RuleMatch::Person => people
            .iter()
            .flatten()
            .any(|identity| identity.remote_id == rule.match_value),
        RuleMatch::Channel => facts.conversation.remote_id == rule.match_value,
        RuleMatch::Domain => people
            .iter()
            .flatten()
            .filter_map(|identity| identity.address.as_deref())
            .filter_map(|address| address.rsplit_once('@'))
            .any(|(_, domain)| domain.eq_ignore_ascii_case(&rule.match_value)),
    };
    // The newest rule wins.
    let rule = rules.iter().rev().find(|rule| {
        rule.account_key
            .is_none_or(|key| key == facts.conversation.account_key)
            && matches(rule)
    })?;
    Some(match rule.target {
        RuleTarget::NeedsYou => {
            Placement::new(GroupKind::NeedsYou, Reason::Rule, awaiting_me(facts))
        }
        RuleTarget::Agents => Placement::new(GroupKind::Agents, Reason::Rule, awaiting_me(facts)),
        RuleTarget::Rest => Placement::new(GroupKind::Rest, Reason::Rule, false),
    })
}

/// View of a stored approval.
pub(crate) fn approval_view(approval: &ApprovalRecord) -> ApprovalView {
    use acoro_store::ApprovalStatus as Stored;
    let status = match approval.status {
        Stored::Pending => ApprovalStatus::Pending,
        Stored::Approved => ApprovalStatus::Approved,
        Stored::Rejected => ApprovalStatus::Rejected,
        Stored::Expired => ApprovalStatus::Expired,
        Stored::AnsweredElsewhere => ApprovalStatus::AnsweredElsewhere,
    };
    let answered = matches!(
        status,
        ApprovalStatus::Approved | ApprovalStatus::Rejected | ApprovalStatus::AnsweredElsewhere
    );
    ApprovalView {
        id: approval.id.to_string(),
        agent: approval.agent.clone(),
        command: approval.command.clone(),
        cwd: approval.cwd.clone(),
        requested_at: rfc3339(approval.requested_at),
        expires_at: approval.expires_at.map(rfc3339),
        answered_at: if answered {
            approval.decided_at.map(rfc3339)
        } else {
            None
        },
        status,
    }
}

/// View of a stored outbox state.
pub(crate) fn outbox_state(state: acoro_store::OutboxStatus) -> OutboxState {
    use acoro_store::OutboxStatus as Stored;
    match state {
        Stored::Queued => OutboxState::Queued,
        Stored::Sending => OutboxState::Sending,
        Stored::Sent => OutboxState::Sent,
        Stored::Unconfirmed => OutboxState::Unconfirmed,
        Stored::Failed => OutboxState::Failed,
    }
}

fn triage_state(state: TriageStatus) -> TriageState {
    match state {
        TriageStatus::Open => TriageState::Open,
        TriageStatus::Snoozed => TriageState::Snoozed,
        TriageStatus::Done => TriageState::Done,
    }
}

fn agent_state(state: &str) -> AgentState {
    match state {
        "waiting" => AgentState::Waiting,
        "ended" => AgentState::Ended,
        _ => AgentState::Working,
    }
}

/// An agent session nobody waits for. It stays under its agent, out of the inbox and of the close
/// of the day.
pub(crate) fn is_over(facts: &ConversationFacts) -> bool {
    facts.conversation.kind == "agentSession"
        && facts.conversation.agent_state.as_deref() == Some("ended")
        && facts.pending_approval.is_none()
}

/// Last part of a folder path, such as `tienda-web` for `~/proyectos/tienda-web`.
fn folder_name(folder: &str) -> String {
    folder
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(folder)
        .to_owned()
}

/// Title and channel of a row: who, and where.
fn names(facts: &ConversationFacts) -> (String, Option<String>) {
    let conversation = &facts.conversation;
    let topic = conversation.title.clone();
    let author = facts
        .last_incoming_author
        .as_ref()
        .map(|identity| identity.display_name.clone())
        .or_else(|| {
            facts
                .last_incoming
                .as_ref()
                .map(|message| message.author_name.clone())
        })
        .filter(|name| !name.is_empty());
    let counterpart = facts
        .counterpart
        .as_ref()
        .map(|identity| identity.display_name.clone());
    match conversation.kind.as_str() {
        "direct" => (counterpart.or(author).unwrap_or(topic), None),
        "channel" | "thread" | "mail" => match author {
            Some(author) => (author, Some(topic)),
            None => (topic, None),
        },
        "agentSession" => {
            let agent = counterpart
                .or_else(|| {
                    facts
                        .latest_approval
                        .as_ref()
                        .map(|approval| approval.agent.clone())
                })
                .or(author)
                .unwrap_or_else(|| topic.clone());
            let place = conversation.folder.as_deref().map_or(topic, folder_name);
            (agent, Some(place))
        }
        "modelChat" => (
            counterpart.or(author).unwrap_or_else(|| topic.clone()),
            Some(topic),
        ),
        _ => (topic, None),
    }
}

/// Start of a text on one line.
fn preview(text: &str) -> String {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        if line.chars().count() > PREVIEW_CHARS {
            break;
        }
    }
    if line.chars().count() > PREVIEW_CHARS {
        let mut cut: String = line.chars().take(PREVIEW_CHARS - 1).collect();
        cut.push('…');
        return cut;
    }
    line
}

/// A conversation as a row, with the time it sorts by.
pub(crate) fn row(facts: &ConversationFacts, placement: &Placement) -> (ConversationRow, i64) {
    let conversation = &facts.conversation;
    let (title, channel) = names(facts);
    let approval = facts
        .pending_approval
        .as_ref()
        .or(facts.latest_approval.as_ref());
    let last_at = facts
        .last
        .as_ref()
        .map(|message| message.sent_at)
        .max(approval.map(|approval| approval.requested_at))
        .unwrap_or(conversation.updated_at);
    let lamp = match facts.triage.state {
        TriageStatus::Snoozed => Lamp::Hold,
        TriageStatus::Open if placement.lit => Lamp::On,
        _ => Lamp::Off,
    };
    let row = ConversationRow {
        id: conversation.id.to_string(),
        account_id: facts.account_id.clone(),
        source: SourceKind::parse(&facts.source),
        title,
        channel,
        preview: facts
            .last
            .as_ref()
            .map(|message| preview(&message.body))
            .unwrap_or_default(),
        last_from_me: facts.last.as_ref().is_some_and(|message| message.from_me),
        last_at: rfc3339(last_at),
        lamp,
        state: triage_state(facts.triage.state),
        snoozed_until: match facts.triage.state {
            TriageStatus::Snoozed => facts.triage.snoozed_until.map(rfc3339),
            _ => None,
        },
        reason: placement.reason,
        agent_state: conversation.agent_state.as_deref().map(agent_state),
        is_new: placement.is_new,
        unread: facts.unread,
        approval: approval.map(approval_view),
        outbox: facts.outbox.map(outbox_state),
    };
    (row, last_at)
}

/// Everything a snapshot is made of.
pub(crate) struct SnapshotInput {
    pub(crate) now: i64,
    pub(crate) moment: Moment,
    /// Open and snoozed conversations.
    pub(crate) facts: Vec<ConversationFacts>,
    /// Conversations done in the last day, most recent first.
    pub(crate) done: Vec<ConversationFacts>,
    pub(crate) accounts: Vec<AccountRecord>,
    pub(crate) rules: Vec<RuleRecord>,
    /// Connection state of the accounts running now.
    pub(crate) statuses: HashMap<String, ConnectionStatus>,
}

struct Ranked {
    row: ConversationRow,
    last_at: i64,
    lit: bool,
    approval_pending: bool,
    is_new: bool,
}

/// Places every conversation and builds what the panel shows.
pub(crate) fn snapshot(input: SnapshotInput) -> Snapshot {
    let mut needs_you = Vec::new();
    let mut agents = Vec::new();
    let mut rest = Vec::new();
    let mut held = Vec::new();
    let mut lines: HashMap<String, (u32, bool)> = HashMap::new();
    let mut waiting = 0u32;

    for facts in &input.facts {
        if facts.last.is_none() && facts.latest_approval.is_none() {
            continue;
        }
        let placement = place(facts, &input.rules);
        let (row, last_at) = row(facts, &placement);
        match facts.triage.state {
            TriageStatus::Snoozed => {
                held.push((facts.triage.snoozed_until.unwrap_or(i64::MAX), last_at, row));
            }
            TriageStatus::Open => {
                let line = lines.entry(facts.account_id.clone()).or_default();
                if placement.group != GroupKind::Rest {
                    line.0 += 1;
                }
                if row.lamp == Lamp::On {
                    line.1 = true;
                    waiting += 1;
                }
                let ranked = Ranked {
                    row,
                    last_at,
                    lit: placement.lit,
                    approval_pending: facts.pending_approval.is_some(),
                    is_new: placement.is_new,
                };
                match placement.group {
                    GroupKind::NeedsYou => needs_you.push(ranked),
                    GroupKind::Agents => agents.push(ranked),
                    GroupKind::Rest => rest.push(ranked),
                }
            }
            TriageStatus::Done => {}
        }
    }

    needs_you.sort_by_key(|r| (Reverse(r.lit), Reverse(r.last_at)));
    agents.sort_by_key(|r| {
        (
            Reverse(r.approval_pending),
            Reverse(r.lit),
            Reverse(r.last_at),
        )
    });
    rest.sort_by_key(|r| (Reverse(r.is_new), Reverse(r.last_at)));
    rest.truncate(REST_LIMIT);
    held.sort_by_key(|(until, last_at, _)| (*until, Reverse(*last_at)));

    let done = input
        .done
        .iter()
        .map(|facts| row(facts, &place(facts, &input.rules)).0)
        .collect();

    let sources = input
        .accounts
        .iter()
        .map(|account| {
            let (open, lit) = lines.get(&account.id).copied().unwrap_or_default();
            SourceLine {
                account_id: account.id.clone(),
                source: SourceKind::parse(&account.source),
                name: account.name.clone(),
                can_reply: crate::inbox::capabilities(account).send_messages,
                status: input
                    .statuses
                    .get(&account.id)
                    .copied()
                    .unwrap_or(ConnectionStatus::Offline),
                open,
                lit,
            }
        })
        .collect();

    let rows = |ranked: Vec<Ranked>| ranked.into_iter().map(|r| r.row).collect();
    Snapshot {
        generated_at: rfc3339(input.now),
        moment: input.moment,
        groups: vec![
            Group {
                kind: GroupKind::NeedsYou,
                rows: rows(needs_you),
            },
            Group {
                kind: GroupKind::Agents,
                rows: rows(agents),
            },
            Group {
                kind: GroupKind::Rest,
                rows: rows(rest),
            },
        ],
        held: held.into_iter().map(|(_, _, row)| row).collect(),
        done,
        sources,
        waiting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acoro_store::{ConversationRecord, MessageRecord, TriageRecord};

    fn identity(remote: &str, name: &str) -> IdentityRecord {
        IdentityRecord {
            id: 1,
            account_key: 1,
            remote_id: remote.into(),
            display_name: name.into(),
            address: None,
            is_me: false,
            contact: false,
            written_to_at: None,
            first_seen_at: 0,
        }
    }

    fn message(from_me: bool, sent_at: i64) -> MessageRecord {
        MessageRecord {
            id: sent_at,
            account_key: 1,
            conversation_id: 1,
            remote_id: Some(format!("m{sent_at}")),
            client_id: None,
            author_id: Some(1),
            author_name: "Laura Méndez".into(),
            from_me,
            sent_at,
            body_format: "plain".into(),
            body: "¿Puedes revisar la propuesta antes de las 4?".into(),
            mentions_me: false,
            to_me: false,
            recipient_count: None,
            bulk: false,
            reply_to: None,
            edited_at: None,
            deleted: false,
        }
    }

    fn facts(kind: &str) -> ConversationFacts {
        let incoming = message(false, 10);
        ConversationFacts {
            conversation: ConversationRecord {
                id: 1,
                account_key: 1,
                remote_id: "c1".into(),
                kind: kind.into(),
                title: "Diseño".into(),
                folder: None,
                counterpart_id: None,
                muted: false,
                following: false,
                agent_state: None,
                archived: None,
                placeholder: false,
                read_up_to: None,
                created_at: 0,
                updated_at: 0,
            },
            account_id: "cuenta".into(),
            source: "mattermost".into(),
            triage: TriageRecord {
                conversation_id: 1,
                state: TriageStatus::Open,
                snoozed_until: None,
                changed_at: 0,
            },
            last: Some(incoming.clone()),
            last_incoming: Some(incoming),
            last_incoming_author: Some(identity("u_laura", "Laura Méndez")),
            counterpart: None,
            my_last_at: None,
            unread: 1,
            mention_pending: false,
            pending_approval: None,
            latest_approval: None,
            outbox: None,
        }
    }

    fn placed(facts: &ConversationFacts) -> (GroupKind, Reason, bool) {
        let placement = place(facts, &[]);
        (placement.group, placement.reason, placement.lit)
    }

    #[test]
    fn channels_need_you_only_with_a_mention() {
        let mut channel = facts("channel");
        assert_eq!(
            placed(&channel),
            (GroupKind::Rest, Reason::ChannelNoMention, false)
        );
        channel.mention_pending = true;
        assert_eq!(
            placed(&channel),
            (GroupKind::NeedsYou, Reason::Mention, true)
        );
        channel.conversation.muted = true;
        assert_eq!(
            placed(&channel),
            (GroupKind::NeedsYou, Reason::Mention, false)
        );
    }

    #[test]
    fn a_direct_message_from_someone_new_goes_first_in_the_rest() {
        let mut direct = facts("direct");
        let placement = place(&direct, &[]);
        assert_eq!(
            (placement.group, placement.reason, placement.is_new),
            (GroupKind::Rest, Reason::NewPerson, true)
        );

        direct.last_incoming_author.as_mut().unwrap().contact = true;
        assert_eq!(
            placed(&direct),
            (GroupKind::NeedsYou, Reason::DirectMessage, true)
        );

        // Answered: still in its group, but nobody waits.
        direct.last = Some(message(true, 20));
        direct.my_last_at = Some(20);
        assert_eq!(
            placed(&direct),
            (GroupKind::NeedsYou, Reason::DirectMessage, false)
        );

        // The answer did not leave: they still wait.
        direct.last.as_mut().unwrap().remote_id = None;
        direct.outbox = Some(OutboxStatus::Queued);
        assert!(!placed(&direct).2);
        direct.outbox = Some(OutboxStatus::Failed);
        assert!(placed(&direct).2);
    }

    #[test]
    fn mail_needs_you_from_people_you_wrote_to() {
        let mut mail = facts("mail");
        mail.last_incoming.as_mut().unwrap().to_me = true;
        mail.last_incoming.as_mut().unwrap().recipient_count = Some(1);
        assert_eq!(placed(&mail), (GroupKind::Rest, Reason::NewPerson, false));

        mail.last_incoming_author.as_mut().unwrap().written_to_at = Some(1);
        assert_eq!(
            placed(&mail),
            (GroupKind::NeedsYou, Reason::MailToYou, true)
        );

        mail.last_incoming.as_mut().unwrap().to_me = false;
        assert_eq!(placed(&mail), (GroupKind::Rest, Reason::Group, false));

        mail.last_incoming.as_mut().unwrap().bulk = true;
        assert_eq!(placed(&mail), (GroupKind::Rest, Reason::Newsletter, false));
    }

    #[test]
    fn agents_wait_after_their_turn_and_approvals_come_first() {
        let mut session = facts("agentSession");
        session.conversation.agent_state = Some("working".into());
        assert_eq!(
            placed(&session),
            (GroupKind::Agents, Reason::AgentWaiting, false)
        );
        session.conversation.agent_state = Some("waiting".into());
        assert_eq!(
            placed(&session),
            (GroupKind::Agents, Reason::AgentWaiting, true)
        );
        session.conversation.agent_state = Some("ended".into());
        assert!(!placed(&session).2 && is_over(&session));
        session.pending_approval = Some(ApprovalRecord {
            id: 1,
            account_key: 1,
            conversation_id: 1,
            remote_id: "ap1".into(),
            agent: "Claude Code".into(),
            command: "git push origin arreglo-cobro-duplicado".into(),
            cwd: "~/proyectos/tienda-web".into(),
            description: None,
            requested_at: 5,
            expires_at: None,
            status: acoro_store::ApprovalStatus::Pending,
            decided_at: None,
        });
        assert_eq!(
            placed(&session),
            (GroupKind::Agents, Reason::ApprovalPending, true)
        );
    }

    #[test]
    fn the_newest_rule_wins_but_approvals_stay_with_agents() {
        let channel = facts("channel");
        let rules = vec![
            RuleRecord {
                id: 1,
                account_key: None,
                match_kind: RuleMatch::Channel,
                match_value: "c1".into(),
                target: RuleTarget::Rest,
            },
            RuleRecord {
                id: 2,
                account_key: Some(1),
                match_kind: RuleMatch::Person,
                match_value: "u_laura".into(),
                target: RuleTarget::NeedsYou,
            },
        ];
        let placement = place(&channel, &rules);
        assert_eq!(
            (placement.group, placement.reason, placement.lit),
            (GroupKind::NeedsYou, Reason::Rule, true)
        );
        let other_account = RuleRecord {
            account_key: Some(2),
            ..rules[1].clone()
        };
        let placement = place(&channel, &[rules[0].clone(), other_account]);
        assert_eq!(
            (placement.group, placement.reason),
            (GroupKind::Rest, Reason::Rule)
        );
    }

    #[test]
    fn rows_name_who_and_where() {
        let channel = facts("channel");
        let (laura, _) = row(&channel, &place(&channel, &[]));
        assert_eq!(laura.title, "Laura Méndez");
        assert_eq!(laura.channel.as_deref(), Some("Diseño"));

        let mut session = facts("agentSession");
        session.conversation.folder = Some("~/proyectos/tienda-web".into());
        session.counterpart = Some(identity("a_claude", "Claude Code"));
        let (claude, _) = row(&session, &place(&session, &[]));
        assert_eq!(claude.title, "Claude Code");
        assert_eq!(claude.channel.as_deref(), Some("tienda-web"));
    }

    #[test]
    fn previews_fit_on_one_line() {
        assert_eq!(
            preview("  Hola.\n\nTe adjunto   el contrato. "),
            "Hola. Te adjunto el contrato."
        );
        let long = "palabra ".repeat(100);
        let short = preview(&long);
        assert_eq!(short.chars().count(), PREVIEW_CHARS);
        assert!(short.ends_with('…'));
    }
}
