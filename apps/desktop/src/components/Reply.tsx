// SPDX-License-Identifier: GPL-3.0-or-later
// The reply under an open line: write and send, or settle the conversation without answering.
// It says where the answer goes before it leaves.

import { useId, useRef } from 'react';
import { useApp } from '../lib/app';
import { SEND_ARIA, SEND_KEY } from '../lib/keys';
import type { ConversationRow } from '../lib/types';

/** The one place where a session goes on. */
export interface Go {
  label: string;
  run: () => void;
}

interface Props {
  row: ConversationRow;
  canReply: boolean;
  /** Where the answer goes, or why it is not written here. */
  note?: string;
  draft: string;
  busy: boolean;
  onDraft: (text: string) => void;
  onSend: (text: string) => void;
  onDone: () => void;
  onSnooze: () => void;
  /** The conversation is an agent session, which also goes on somewhere else. */
  go?: Go;
}

export function Reply({ row, canReply, note, draft, busy, onDraft, onSend, onDone, onSnooze, go }: Props) {
  const { t } = useApp();
  const about = useId();
  const field = useRef<HTMLTextAreaElement>(null);
  const send = () => {
    const text = draft.trim();
    if (text) onSend(text);
    else field.current?.focus();
  };
  return (
    <div>
      {canReply && (
        <textarea
          ref={field}
          rows={1}
          value={draft}
          aria-label={t.replyTo(row.title)}
          aria-describedby={note ? about : undefined}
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
      {note && (
        <p id={about} className={canReply ? 'meta goes' : 'meta'}>
          {note}
        </p>
      )}
      <div className="acts">
        {canReply && (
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
        {go && (
          <button type="button" className={canReply ? 'btn' : 'btn p'} data-key="O" aria-keyshortcuts="O" disabled={busy} onClick={go.run}>
            {go.label}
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
