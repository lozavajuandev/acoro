// SPDX-License-Identifier: GPL-3.0-or-later
// The status line at the bottom: what just happened and how to take it back, or else the quiet
// state of the sources.

import type { ReactNode, Ref } from 'react';
import type { Last } from '../lib/actions';
import { useApp } from '../lib/app';

interface Props {
  last: Last | null;
  onUndo: () => void;
  onRetry: () => void;
  /** Shown when nothing just happened. Without it the line hides. */
  children?: ReactNode;
  ref?: Ref<HTMLDivElement>;
}

export function Foot({ last, onUndo, onRetry, children, ref }: Props) {
  const { t } = useApp();
  return (
    <div ref={ref} className="foot" role="status" hidden={!last && !children}>
      {last ? (
        <>
          {last.text}
          {last.undo && (
            <button type="button" className="link" onClick={onUndo}>
              {t.undo}
            </button>
          )}
          {last.retry && (
            <button type="button" className="link" onClick={onRetry}>
              {t.retry}
            </button>
          )}
        </>
      ) : (
        children
      )}
    </div>
  );
}
