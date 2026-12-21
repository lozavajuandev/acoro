// SPDX-License-Identifier: GPL-3.0-or-later
// Keyboard shortcuts. Each view listens on the document, but only the view touched last answers:
// in the browser preview the panel and the window share one page.

import { useEffect, useEffectEvent, type RefObject } from 'react';

export const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
export const SEND_KEY = isMac ? '⌘↩' : 'Ctrl ↩';
export const SEND_ARIA = isMac ? 'Meta+Enter' : 'Control+Enter';
export const SEARCH_KEY = isMac ? '⌘K' : 'Ctrl K';
export const SEARCH_ARIA = isMac ? 'Meta+K' : 'Control+K';

/** True while the person types in a field: single letters are text, not shortcuts. */
export const typing = (e: KeyboardEvent) =>
  e.target instanceof Element && !!e.target.closest('input, textarea, select, [contenteditable="true"]');

/** The lowercase letter of a key pressed without modifiers, or "". */
export const plainKey = (e: KeyboardEvent) =>
  e.key.length === 1 && !e.metaKey && !e.ctrlKey && !e.altKey ? e.key.toLowerCase() : '';

/** The modifier of app shortcuts: ⌘ on the Mac, Ctrl elsewhere. */
export const command = (e: KeyboardEvent) => (isMac ? e.metaKey : e.ctrlKey);

let active: HTMLElement | null = null;

export function useKeys(root: RefObject<HTMLElement | null>, handler: (e: KeyboardEvent) => void): void {
  const onKey = useEffectEvent((e: KeyboardEvent) => handler(e));
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    active ??= el;
    const claim = () => {
      active = el;
    };
    const listen = (e: KeyboardEvent) => {
      if (active === el && !e.defaultPrevented) onKey(e);
    };
    el.addEventListener('focusin', claim);
    el.addEventListener('pointerdown', claim);
    document.addEventListener('keydown', listen);
    return () => {
      el.removeEventListener('focusin', claim);
      el.removeEventListener('pointerdown', claim);
      document.removeEventListener('keydown', listen);
      if (active === el) active = null;
    };
  }, [root]);
}
