// SPDX-License-Identifier: GPL-3.0-or-later
// The view types the Rust core sends to the views. They mirror `acoro_core::view`.

export type Moment = 'work' | 'close' | 'rest';
export type GroupKind = 'needsYou' | 'agents' | 'rest';
export type SourceKind = 'mattermost' | 'mail' | 'whatsapp' | 'agent' | 'model' | 'telegram' | 'slack' | 'googleChat' | 'teams' | 'other';
export type Lamp = 'on' | 'hold' | 'off';
export type TriageState = 'open' | 'snoozed' | 'done';
export type OutboxState = 'queued' | 'sending' | 'sent' | 'unconfirmed' | 'failed';
export type ApprovalStatus = 'pending' | 'approved' | 'rejected' | 'expired' | 'answeredElsewhere';
export type ConnectionStatus = 'connected' | 'connecting' | 'reconnecting' | 'offline' | 'needsReauth';
export type Reason =
  | 'directMessage'
  | 'mention'
  | 'threadYouFollow'
  | 'mailToYou'
  | 'approvalPending'
  | 'agentWaiting'
  | 'newsletter'
  | 'channelNoMention'
  | 'group'
  | 'newPerson'
  | 'rule';
export type Decision = 'once' | 'reject';
export type AgentState = 'waiting' | 'ended' | 'working';

export interface Snapshot {
  generatedAt: string;
  moment: Moment;
  /** Always three groups, in the order needsYou, agents, rest. */
  groups: Group[];
  /** Snoozed conversations, soonest first. */
  held: ConversationRow[];
  /** Conversations marked done in the last day, most recent first. */
  done: ConversationRow[];
  sources: SourceLine[];
  /** Lit lamps. */
  waiting: number;
}

export interface Group {
  kind: GroupKind;
  rows: ConversationRow[];
}

export interface SourceLine {
  canReply: boolean;
  accountId: string;
  source: SourceKind;
  name: string;
  status: ConnectionStatus;
  open: number;
  lit: boolean;
}

export interface ConversationRow {
  id: string;
  accountId: string;
  source: SourceKind;
  /** Person, channel or agent. */
  title: string;
  /** Channel, mail subject or agent folder. */
  channel: string | null;
  preview: string;
  lastFromMe: boolean;
  lastAt: string;
  lamp: Lamp;
  state: TriageState;
  snoozedUntil: string | null;
  reason: Reason;
  /** Agent sessions: whether the agent works or waits for the person. */
  agentState: AgentState | null;
  isNew: boolean;
  unread: number;
  approval: ApprovalView | null;
  outbox: OutboxState | null;
}

export interface ApprovalView {
  id: string;
  agent: string;
  command: string;
  cwd: string;
  requestedAt: string;
  expiresAt: string | null;
  /** When the person answered, if they did. */
  answeredAt: string | null;
  status: ApprovalStatus;
}

export interface MessageView {
  id: string;
  author: string;
  fromMe: boolean;
  sentAt: string;
  text: string;
  outbox: OutboxState | null;
  /** Why it did not leave, or may not have, in a word of the connector. */
  trouble?: string | null;
}

export interface ConversationDetail {
  row: ConversationRow;
  messages: MessageView[];
}

export interface SearchHit {
  conversationId: string;
  messageId: string;
  title: string;
  source: SourceKind;
  /** Matches are wrapped in U+0002 and U+0003. */
  snippet: string;
  sentAt: string;
}

export interface DeferResult {
  count: number;
  until: string;
  undo: string;
}

export type CoreEvent =
  | { type: 'inboxChanged' }
  | { type: 'outboxChanged'; conversationId: string }
  | { type: 'sourceStatus'; accountId: string; status: ConnectionStatus };
