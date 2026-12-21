// SPDX-License-Identifier: GPL-3.0-or-later
// What a person does to a conversation, and the status line that reports it with a way back.

import { useCallback, useEffect, useState } from 'react';
import { useApp } from './app';
import { nextWorkday } from './time';
import type { ConversationRow, Decision } from './types';

export interface Last {
  text: string;
  /** The conversation the action was on, to select it again after undoing. */
  id?: string;
  undo?: () => Promise<void>;
  retry?: () => Promise<void>;
  /** A reply the status line follows through the outbox. */
  send?: { conversationId: string; messageId: string; title: string };
}

export function useTriage() {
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
        send: { conversationId: row.id, messageId: m.id, title: row.title },
      };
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

  return { last, setLast, busy, run, done, snooze, reply, answer };
}
