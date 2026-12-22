// SPDX-License-Identifier: GPL-3.0-or-later
// An agent asking to run a command: the whole command, the folder it would run in, and two
// answers of equal weight. There is no shortcut and no "always".

import { useApp } from '../lib/app';
import { reveal } from '../lib/reveal';
import { clock } from '../lib/time';
import type { ApprovalStatus, ConversationRow, Decision } from '../lib/types';
import { Icon, type IconName } from './Icons';

const MARK: Record<Exclude<ApprovalStatus, 'pending'>, IconName> = {
  approved: 'ok',
  rejected: 'no',
  expired: 'later',
  answeredElsewhere: 'done',
};

interface Props {
  row: ConversationRow;
  busy: boolean;
  onAnswer: (decision: Decision) => void;
}

export function Approval({ row, busy, onAnswer }: Props) {
  const { t, lang } = useApp();
  const asked = row.approval;
  if (!asked) return null;
  const answered = asked.answeredAt ? new Date(asked.answeredAt) : null;
  return (
    <div>
      <pre className="cmd">{reveal(asked.command)}</pre>
      <p className="meta where">{t.inFolder(reveal(asked.cwd))}</p>
      <div className="acts">
        {asked.status === 'pending' ? (
          <>
            <button type="button" className="btn" disabled={busy} onClick={() => onAnswer('once')}>
              {t.allowOnce}
            </button>
            <button type="button" className="btn" disabled={busy} onClick={() => onAnswer('reject')}>
              {t.reject}
            </button>
          </>
        ) : (
          <span className="state">
            <Icon name={MARK[asked.status]} />
            {t.approval(asked.status, answered ? clock(answered, lang) : '', answered?.getHours() ?? 0)}
          </span>
        )}
      </div>
    </div>
  );
}
