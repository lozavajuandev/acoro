// SPDX-License-Identifier: GPL-3.0-or-later
// The views talk to the Rust core through this interface: Tauri commands inside the app, and an
// in-memory stand-in with fictional data in a plain browser and in tests.

import type {
  ApprovalView,
  ConversationDetail,
  CoreEvent,
  Decision,
  DeferResult,
  MessageView,
  Moment,
  SearchHit,
  Snapshot,
} from './types';

export type Agent = 'codex' | 'claude';
export type Clients = Record<Agent, boolean> & { folders: boolean };
export type Provider = 'openai' | 'claude' | 'slack' | 'gmail' | 'googlechat' | 'teams' | 'mattermost' | 'agents';
export type SourceRequest = { provider: Provider } & (
  | { action: 'connect'; target: string; secret: string }
  | { action: 'oauth'; clientId: string; target?: string; secret?: string }
  | { action: 'select'; target: string }
  | { action: 'refresh' | 'disconnect' | 'cancel' }
);

/** Where an agent session goes on: the app that runs it, a terminal of Inbox, or an answer from here. */
export interface Origin {
  app: string | null;
  resume: boolean;
  reply: boolean;
}

/** Who is in with the account of the Sielio suite. */
export interface Person {
  id: string;
  name: string;
  email: string;
}
export type SielioAction = 'read' | 'enter' | 'cancel' | 'check' | 'leave' | 'manage';

export interface Api {
  onRooms?(cb: (rooms: [string, string][]) => void): () => void;
  agentClients?(): Promise<Clients>;
  oauthClients?(): Promise<Partial<Record<Provider, string | null>>>;
  manageSource?(input: SourceRequest): Promise<void>;
  /** The optional account of the suite. It answers who is in after the action. */
  sielio?(action: SielioAction): Promise<Person | null>;
  origin?(id: string): Promise<Origin>;
  /** Shell: show the app that runs an agent session. */
  openOrigin?(id: string): Promise<void>;
  snapshot(): Promise<Snapshot>;
  conversation(id: string): Promise<ConversationDetail>;
  reply(id: string, text: string): Promise<MessageView>;
  done(id: string): Promise<void>;
  snooze(id: string, until: string): Promise<void>;
  reopen(id: string): Promise<void>;
  respondApproval(approvalId: string, decision: Decision): Promise<ApprovalView>;
  retrySend(messageId: string): Promise<void>;
  search(query: string, limit?: number): Promise<SearchHit[]>;
  deferRestOfDay(): Promise<DeferResult>;
  undoDefer(token: string): Promise<void>;
  /** Calls back on every change in the core. Returns a function that stops listening. */
  onChange(cb: (event: CoreEvent) => void): () => void;
  /** The system language, when the app knows it. */
  locale(): Promise<string | null>;
  /** Shell: the full window was asked to show one conversation. Returns a function that stops listening. */
  onOpenConversation(cb: (conversationId: string) => void): () => void;
  /** Shell: open the full window, optionally on one conversation. */
  openWindow(conversationId?: string): Promise<void>;
  /** Shell: hide the menu bar panel. */
  hidePanel(): Promise<void>;
  /** Shell: fit the panel window to its content. */
  fitPanel(height: number): Promise<void>;
  /** Shell: the panel just opened. Returns a function that stops listening. */
  onPanelShown(cb: () => void): () => void;
  /** Shell: the panel painted after opening, so the app can log how long that took. */
  panelPainted(): Promise<void>;
  /** Development: force a moment of the day, or null to follow the clock. */
  setMomentOverride(moment: Moment | null): Promise<void>;
}

export const inTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function tauriApi(): Promise<Api> {
  const { invoke } = await import('@tauri-apps/api/core');
  const { listen } = await import('@tauri-apps/api/event');
  // `listen` resolves later; a caller that stops before then must still stop.
  const subscribe = <T>(event: string, cb: (payload: T) => void) => {
    let stop: (() => void) | null = null;
    let stopped = false;
    listen<T>(event, (e) => cb(e.payload)).then((un) => {
      if (stopped) un();
      else stop = un;
    });
    return () => {
      stopped = true;
      stop?.();
    };
  };
  return {
    onRooms: (cb) => subscribe<[string, string][]>('acoro://slack-rooms', cb),
    agentClients: () => invoke('agent_clients'),
    oauthClients: () => invoke('oauth_clients'),
    manageSource: (input) => invoke('manage_source', { ...input }),
    sielio: (action) => invoke('sielio', { action }),
    origin: (id) => invoke('origin', { id }),
    openOrigin: (id) => invoke('open_origin', { id }),
    snapshot: () => invoke('snapshot'),
    conversation: (id) => invoke('conversation', { id }),
    reply: (id, text) => invoke('reply', { id, text }),
    done: (id) => invoke('done', { id }),
    snooze: (id, until) => invoke('snooze', { id, until }),
    reopen: (id) => invoke('reopen', { id }),
    respondApproval: (approvalId, decision) => invoke('respond_approval', { approvalId, decision }),
    retrySend: (messageId) => invoke('retry_send', { messageId }),
    search: (query, limit = 50) => invoke('search', { query, limit }),
    deferRestOfDay: () => invoke('defer_rest_of_day'),
    undoDefer: (token) => invoke('undo_defer', { token }),
    onChange: (cb) => subscribe<CoreEvent>('acoro://core', cb),
    onOpenConversation: (cb) => subscribe<string>('acoro://open-conversation', cb),
    locale: () => invoke('locale'),
    openWindow: (conversationId) => invoke('open_window', { conversationId: conversationId ?? null }),
    hidePanel: () => invoke('hide_panel'),
    fitPanel: (height) => invoke('fit_panel', { height }),
    onPanelShown: (cb) => subscribe<null>('acoro://panel-shown', () => cb()),
    panelPainted: () => invoke('panel_painted'),
    setMomentOverride: (moment) => invoke('set_moment_override', { moment }),
  };
}

/** Fictional data inside the real app: the inbox is the stand-in, the windows are real. */
function withShell(data: Api, shell: Api): Api {
  return {
    ...data,
    locale: shell.locale,
    onOpenConversation: shell.onOpenConversation,
    openWindow: shell.openWindow,
    hidePanel: shell.hidePanel,
    fitPanel: shell.fitPanel,
    onPanelShown: shell.onPanelShown,
    panelPainted: shell.panelPainted,
  };
}

let current: Promise<Api> | null = null;

/**
 * The API for this run: the real core inside the app, the fictional stand-in in a browser. With
 * VITE_ACORO_MOCK=1 the app keeps its real windows but shows the fictional day.
 */
export function api(): Promise<Api> {
  if (!current) {
    const mock = () => import('./mock').then((m) => m.createMockApi());
    if (!inTauri()) current = mock();
    else if (import.meta.env.VITE_ACORO_MOCK !== '1') current = tauriApi();
    else current = Promise.all([mock(), tauriApi()]).then(([data, shell]) => withShell(data, shell));
  }
  return current;
}
