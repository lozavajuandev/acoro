// SPDX-License-Identifier: GPL-3.0-or-later
// In a plain browser: the panel and the window side by side, with the fictional day.

import { Panel } from './Panel';
import { Window } from './Window';

export function Preview() {
  return (
    <div className="preview">
      <Panel standalone />
      <div className="frame">
        <Window />
      </div>
    </div>
  );
}
