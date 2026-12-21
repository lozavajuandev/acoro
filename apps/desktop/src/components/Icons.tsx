// SPDX-License-Identifier: GPL-3.0-or-later
// Thin stroke icons, drawn on a 16-unit grid. Sources have no colors of their own.

import type { SourceKind } from '../lib/types';

const PATHS = {
  mattermost: <path d="M6.5 3 5 13M11 3 9.5 13M3 6h10.5M2.5 10H13" />,
  mail: (
    <>
      <rect x="2" y="3.5" width="12" height="9" rx="1.5" />
      <path d="m2.5 4.5 5.5 4.5 5.5-4.5" />
    </>
  ),
  whatsapp: <path d="M8 2.5a5.5 5.5 0 0 0-4.7 8.3L2.5 13.5l2.8-.8A5.5 5.5 0 1 0 8 2.5Z" />,
  agent: (
    <>
      <rect x="2" y="3" width="12" height="10" rx="1.5" />
      <path d="m4.8 6.3 2 1.7-2 1.7M8.5 10h2.7" />
    </>
  ),
  other: <circle cx="8" cy="8" r="5.5" />,
  inbox: (
    <>
      <path d="M2 9.5h3.2l1.3 2h3l1.3-2H14" />
      <path d="M3.6 3.5h8.8L14 9.5V12a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 12V9.5Z" />
    </>
  ),
  later: (
    <>
      <circle cx="8" cy="8" r="5.5" />
      <path d="M8 5v3.2l2 1.3" />
    </>
  ),
  done: (
    <>
      <circle cx="8" cy="8" r="5.5" />
      <path d="m5.6 8.2 1.7 1.7 3.2-3.6" />
    </>
  ),
  moon: <path d="M12.5 9.6A5 5 0 1 1 6.4 3.5a4 4 0 0 0 6.1 6.1Z" />,
  ok: <path d="m3.5 8.5 3 3 6-7" />,
  no: <path d="m4.5 4.5 7 7m0-7-7 7" />,
  file: <path d="M9 2H4.5A1.5 1.5 0 0 0 3 3.5v9A1.5 1.5 0 0 0 4.5 14h7a1.5 1.5 0 0 0 1.5-1.5V6L9 2Zm0 0v4h4" />,
};

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
      {PATHS[name]}
    </svg>
  );
}

export function sourceIcon(s: SourceKind): IconName {
  if (s === 'mattermost' || s === 'mail' || s === 'whatsapp') return s;
  if (s === 'agent' || s === 'model') return 'agent';
  return 'other';
}
