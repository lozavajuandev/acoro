// SPDX-License-Identifier: GPL-3.0-or-later
// What a person does to a conversation, and the status line that reports it with a way back.

import { useCallback, useEffect, useState } from 'react';
import { useApp } from './app';
import type { Origin } from './api';
import type { Strings } from './i18n';
import { nextWorkday } from './time';
import type { ConversationRow, Decision, SourceLine } from './types';

/** The account that reads the sessions of Claude Code and Codex. */
export const AGENTS = 'live-agents';
export const isSession = (row: ConversationRow) => row.accountId === AGENTS;

/** A session nobody waits for stays under its agent, out of the inbox and the panel. */
export const isOver = (row: ConversationRow) => row.agentState === 'ended' && row.approval?.status !== 'pending';

const NOWHERE: Origin = { app: null, resume: false, reply: false };
/** Where the session on the screen goes on. It is asked again when the session moves. */
export function useOrigin(row: ConversationRow | null | undefined): Origin | null {
  const { api } = useApp();
  const [known, setKnown] = useState<{ id: string; origin: Origin } | null>(null);
  const id = row && isSession(row) ? row.id : null;
  const moved = row && `${row.agentState} ${row.lastAt}`;
  useEffect(() => {
    if (!id) return;
    let live = true;
    (api.origin?.(id) ?? Promise.resolve(NOWHERE)).then(
      (origin) => live && setKnown({ id, origin }),
      () => live && setKnown({ id, origin: NOWHERE }),
    );
    return () => {
      live = false;
    };
  }, [api, id, moved]);
  return known && known.id === id ? known.origin : null;
}

/** Whether a conversation is answered from here, and what to know first: where it goes, or why not. */
export function answering(row: ConversationRow, sends: boolean, origin: Origin | null, t: Strings): { canReply: boolean; note?: string } {
  if (isSession(row)) {
    const app = origin?.app;
    if (sends && origin?.reply) return { canReply: true, note: app ? t.toApp(app) : t.toSession };
    return { canReply: false, note: origin ? (app ? t.answerInApp(app) : t.answerThere) : '' };
  }
  if (!sends) return { canReply: false, note: t.readOnly };
  return { canReply: true, note: row.source === 'mattermost' && row.channel ? t.toThread(row.title, row.channel) : undefined };
}

export interface Last {
  text: string;
  /** The conversation the action was on, to select it again after undoing. */
  id?: string;
  undo?: () => Promise<void>;
  retry?: () => Promise<void>;
  /** A reply the status line follows through the outbox. */
  send?: { accountId: string; conversationId: string; messageId: string; title: string };
}

export function useTriage(sources: SourceLine[] | undefined) {
  const canReply = (accountId: string) => sources?.find((s) => s.accountId === accountId)?.canReply === true;
  const { api, t, now, when } = useApp();
  const [last, setLast] = useState<Last | null>(null);
  const [busy, setBusy] = useState<ReadonlySet<string>>(() => new Set());

  /** Runs one action on `key`; true when it worked. A failure is reported, never thrown. */
  const run = useCallback(
    async (key: string, action: () => Promise<Last | null>): Promise<boolean> => {
      setBusy((b) => new Set(b).add(key));
      try {
        const next = await action();
        if (next) setLast(next);
        return true;
      } catch (err) {
        console.error(err);
        setLast({ text: t.failed });
        return false;
      } finally {
        setBusy((b) => {
          const left = new Set(b);
          left.delete(key);
          return left;
        });
      }
    },
    [t],
  );

  const done = (row: ConversationRow) =>
    run(row.id, async () => {
      await api.done(row.id);
      return { text: t.doneWho(row.title), id: row.id, undo: () => api.reopen(row.id) };
    });

  const snooze = (row: ConversationRow) =>
    run(row.id, async () => {
      const until = nextWorkday(now).toISOString();
      await api.snooze(row.id, until);
      return { text: t.snoozedWho(row.title, when(until)), id: row.id, undo: () => api.reopen(row.id) };
    });

  const reply = (row: ConversationRow, text: string) =>
    run(row.id, async () => {
      const m = await api.reply(row.id, text);
      return {
        text: t.sendState(m.outbox ?? 'queued', row.title),
        send: { accountId: row.accountId, conversationId: row.id, messageId: m.id, title: row.title },
      };
    });

  const openApp = (row: ConversationRow, app: string) =>
    run(row.id, async () => {
      try {
        await api.openOrigin?.(row.id);
      } catch (err) {
        if (err !== 'missing_app') throw err;
        return { text: t.noApp(app) };
      }
      return { text: t.openedApp(app) };
    });

  // Allow and reject weigh the same and have no shortcut: approving a command is never the easy way out.
  const answer = (row: ConversationRow, decision: Decision) =>
    run(row.id, async () => {
      const asked = row.approval;
      if (!asked) return null;
      const res = await api.respondApproval(asked.id, decision);
      if (res.status === 'approved') return { text: t.allowed(asked.agent) };
      if (res.status === 'rejected') return { text: t.rejected(asked.agent) };
      return { text: t.approval(res.status, '', 0) };
    });

  // Follow the last reply through the outbox. It is called sent only when the core says so.
  const send = last?.send;
  useEffect(() => {
    if (!send) return;
    let live = true;
    const check = async () => {
      const d = await api.conversation(send.conversationId);
      const state = d.messages.find((m) => m.id === send.messageId)?.outbox;
      if (!live || !state) return;
      setLast((cur) =>
        cur?.send !== send
          ? cur
          : { ...cur, text: t.sendState(state, send.title), retry: state === 'failed' ? () => api.retrySend(send.messageId) : undefined },
      );
    };
    void check().catch(() => {});
    const stop = api.onChange((e) => {
      if (e.type === 'outboxChanged' && e.conversationId === send.conversationId) void check().catch(() => {});
    });
    return () => {
      live = false;
      stop();
    };
  }, [api, send, t]);

  const visibleLast = last?.send && !canReply(last.send.accountId) ? { ...last, retry: undefined } : last;
  return { last: visibleLast, setLast, busy, run, done, snooze, reply, answer, openApp, canReply };
}
