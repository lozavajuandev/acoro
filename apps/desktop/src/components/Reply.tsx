// SPDX-License-Identifier: GPL-3.0-or-later
// The reply under an open line: write and send, or settle the conversation without answering.

import { useRef } from 'react';
import { useApp } from '../lib/app';
import { SEND_ARIA, SEND_KEY } from '../lib/keys';
import type { ConversationRow } from '../lib/types';

interface Props {
  row: ConversationRow;
  draft: string;
  busy: boolean;
  onDraft: (text: string) => void;
  onSend: (text: string) => void;
  onDone: () => void;
  onSnooze: () => void;
}

export function Reply({ row, draft, busy, onDraft, onSend, onDone, onSnooze }: Props) {
  const { t, lang } = useApp();
  const readOnly = ['live-gmail', 'live-slack', 'live-googlechat', 'live-teams'].includes(row.accountId);
  const field = useRef<HTMLTextAreaElement>(null);
  const send = () => {
    const text = draft.trim();
    if (text) onSend(text);
    else field.current?.focus();
  };
  return (
    <div>
      {readOnly ? (
        <p className="meta">
          {lang === 'es' ? 'Solo lectura. Los cambios quedan en Inbox.' : 'Read only. Changes stay in Inbox.'}
        </p>
      ) : (
        <textarea
          ref={field}
          rows={1}
          value={draft}
          aria-label={t.replyTo(row.title)}
          placeholder={t.replyTo(row.title)}
          onChange={(e) => onDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
              e.preventDefault();
              send();
            }
          }}
        />
      )}
      <div className="acts">
        {!readOnly && (
          <button
            type="button"
            className="btn p"
            data-key={SEND_KEY}
            aria-keyshortcuts={SEND_ARIA}
            disabled={busy}
            onClick={send}
          >
            {t.send}
          </button>
        )}
        <button type="button" className="btn" data-key="E" aria-keyshortcuts="E" disabled={busy} onClick={onDone}>
          {t.done}
        </button>
        <button type="button" className="btn" data-key="S" aria-keyshortcuts="S" disabled={busy} onClick={onSnooze}>
          {t.snooze}
        </button>
      </div>
    </div>
  );
}
