// SPDX-License-Identifier: GPL-3.0-or-later
// A line of the console: its lamp, who and where, the last message, and when.

import type { ReactNode } from 'react';
import { useApp } from '../lib/app';
import { ago } from '../lib/time';
import type { ConversationRow, Lamp as LampState, SearchHit } from '../lib/types';
import { Icon, sourceIcon } from './Icons';

const LAMP: Record<LampState, string> = { on: 'lamp on', hold: 'lamp hold', off: 'lamp' };

/** Filled when someone waits, a ring when the line is held, a gray ring when nothing waits. */
export const Lamp = ({ lamp }: { lamp: LampState }) => <i className={LAMP[lamp]} aria-hidden="true" />;

interface RowProps {
  row: ConversationRow;
  /** In the panel: the line is open under the row. */
  expanded?: boolean;
  /** In the window: the conversation shown on the right. */
  current?: boolean;
  /** Among the threads of one agent: the thread names the line, and its project says where. */
  byThread?: boolean;
  onSelect: () => void;
}

/** The connector writes "thread · project". */
function threadOf(row: ConversationRow): [string, string | null] {
  if (!row.channel) return [row.title, null];
  const cut = row.channel.lastIndexOf(' · ');
  return cut < 1 ? [row.channel, null] : [row.channel.slice(0, cut), row.channel.slice(cut + 3)];
}

export function Row({ row, expanded, current, byThread, onSelect }: RowProps) {
  const { t, now } = useApp();
  // While a reply is on its way, the time says where it is. While an agent works, it says so.
  const outbox = row.outbox && row.outbox !== 'sent' ? row.outbox : null;
  const says = outbox ? t.outbox(outbox) : row.agentState === 'working' ? t.working : null;
  const [name, where] = byThread ? threadOf(row) : [row.title, row.channel];
  return (
    <button
      type="button"
      className={says ? 'row says' : 'row'}
      data-id={row.id}
      aria-expanded={expanded}
      aria-current={current}
      onClick={onSelect}
    >
      <Lamp lamp={row.lamp} />
      <span className="txt">
        <span className="who">
          <b>
            {name}
            {row.isNew && <span className="tag">{t.newTag}</span>}
          </b>
          <i>
            <span className="ico">
              <Icon name={sourceIcon(row.source)} size={12} />
            </span>
            {/* A direct chat has no channel: the source names the line. */}
            {where ? (
              <>
                <span className="sr">{t.source(row.source)}: </span>
                {where}
              </>
            ) : (
              t.source(row.source)
            )}
          </i>
        </span>
        <span className="prev">
          {row.lastFromMe ? t.youPrefix : ''}
          {row.preview}
        </span>
      </span>
      <span className="time">{says ?? ago(row.lastAt, now, t)}</span>
    </button>
  );
}

interface HitProps {
  hit: SearchHit;
  lamp: LampState;
  current: boolean;
  onSelect: () => void;
}

/** A search result: the conversation, and the message that matched with the match marked. */
export function HitRow({ hit, lamp, current, onSelect }: HitProps) {
  const { t, now } = useApp();
  return (
    <button type="button" className="row" data-id={hit.conversationId} aria-current={current} onClick={onSelect}>
      <Lamp lamp={lamp} />
      <span className="txt">
        <span className="who">
          <b>{hit.title}</b>
          <i>
            <span className="ico">
              <Icon name={sourceIcon(hit.source)} size={12} />
            </span>
            {t.source(hit.source)}
          </i>
        </span>
        <span className="prev">{marked(hit.snippet)}</span>
      </span>
      <span className="time">{ago(hit.sentAt, now, t)}</span>
    </button>
  );
}

/** The core wraps each match in U+0002 and U+0003. */
export function marked(snippet: string): ReactNode[] {
  const out: ReactNode[] = [];
  const match = /\u0002([^\u0003]*)\u0003/g;
  let at = 0;
  let m: RegExpExecArray | null;
  while ((m = match.exec(snippet))) {
    if (m.index > at) out.push(snippet.slice(at, m.index));
    out.push(<mark key={m.index}>{m[1]}</mark>);
    at = m.index + m[0].length;
  }
  if (at < snippet.length) out.push(snippet.slice(at));
  return out;
}
