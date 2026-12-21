// SPDX-License-Identifier: GPL-3.0-or-later
// Shared state for both views: the API, the language, the clock and the latest snapshot.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import type { Api } from './api';
import { STRINGS, detectLang, type Lang, type Strings } from './i18n';
import type { ConversationRow, Snapshot } from './types';
import { whenLabel } from './time';

interface AppState {
  api: Api;
  lang: Lang;
  t: Strings;
  now: Date;
  /** "el lunes a las 9:00" for an ISO time. */
  when: (iso: string) => string;
}

const Ctx = createContext<AppState | null>(null);
const systemClock = () => new Date();

interface ProviderProps {
  api: Api;
  /** Forces a language; otherwise the system's. */
  lang?: Lang;
  /** The time the views see. Tests and review links pin it. */
  clock?: () => Date;
  children: ReactNode;
}

export function AppProvider({ api, lang, clock = systemClock, children }: ProviderProps) {
  const [now, setNow] = useState(clock);
  const [resolved, setResolved] = useState<Lang>(lang ?? detectLang());
  useEffect(() => {
    if (lang) return;
    let live = true;
    api.locale().then((l) => live && l && setResolved(detectLang(l)));
    return () => {
      live = false;
    };
  }, [api, lang]);
  // Relative times ("5 min") move on their own.
  useEffect(() => {
    const id = setInterval(() => setNow(clock()), 30_000);
    return () => clearInterval(id);
  }, [clock]);
  useEffect(() => {
    document.documentElement.lang = resolved;
  }, [resolved]);
  const value = useMemo<AppState>(() => {
    const t = STRINGS[resolved];
    return { api, lang: resolved, t, now, when: (iso: string) => whenLabel(new Date(iso), now, resolved, t) };
  }, [api, resolved, now]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useApp(): AppState {
  const v = useContext(Ctx);
  if (!v) throw new Error('useApp outside AppProvider');
  return v;
}

/**
 * The latest snapshot, refreshed on every change the core reports. `failed` says the last read did
 * not work: the views must not show an empty inbox as "all clear" then.
 */
export function useSnapshot(): { snapshot: Snapshot | null; failed: boolean; refresh: () => Promise<void> } {
  const { api } = useApp();
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [failed, setFailed] = useState(false);
  const seq = useRef(0);
  const refresh = useCallback(async () => {
    const mine = ++seq.current;
    try {
      const s = await api.snapshot();
      // Ignore answers that arrive after a newer request.
      if (mine === seq.current) {
        setSnapshot(s);
        setFailed(false);
      }
    } catch {
      if (mine === seq.current) setFailed(true);
    }
  }, [api]);
  useEffect(() => {
    refresh();
    const stop = api.onChange(() => {
      refresh();
    });
    // The panel stays loaded while hidden; catch up when it shows again.
    const onFocus = () => refresh();
    window.addEventListener('focus', onFocus);
    return () => {
      stop();
      window.removeEventListener('focus', onFocus);
    };
  }, [api, refresh]);
  return { snapshot, failed, refresh };
}

export const reducedMotion = () => typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;


// Conversation IDs are unique within a session. Drop the draft when its source is removed,
// including in the panel, which stays mounted while hidden.
export function useDrafts(snapshot: Snapshot | null) {
  const [drafts, setDrafts] = useState<Record<string, { accountId: string; text: string }>>({});
  useEffect(() => {
    if (!snapshot) return;
    const ids = new Set(snapshot.sources.map((s) => s.accountId));
    setDrafts((prev) => {
      const removed = Object.keys(prev).filter((key) => !ids.has(prev[key].accountId));
      if (!removed.length) return prev;
      const next = { ...prev };
      for (const key of removed) delete next[key];
      return next;
    });
  }, [snapshot]);
  const updateDraft = (row: ConversationRow, text: string) => {
    setDrafts((prev) => {
      const next = { ...prev };
      if (text) next[row.id] = { accountId: row.accountId, text };
      else delete next[row.id];
      return next;
    });
  };
  return { drafts, updateDraft };
}
