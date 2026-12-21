// SPDX-License-Identifier: GPL-3.0-or-later
// The full window: filters and sources on the left, the list in the middle, the whole
// conversation on the right. It follows docs/boceto.html.

import { useEffect, useEffectEvent, useRef, useState, type ReactNode } from 'react';
import { Connections } from '../components/Connections';
import { Approval } from '../components/Approval';
import { Foot } from '../components/Foot';
import { Icon } from '../components/Icons';
import { Reply } from '../components/Reply';
import { HitRow, Row } from '../components/Row';
import { Scene } from '../components/Scene';
import { useTriage } from '../lib/actions';
import { useApp, useDrafts, useSnapshot } from '../lib/app';
import { command, plainKey, SEARCH_ARIA, SEARCH_KEY, typing, useKeys } from '../lib/keys';
import { clock, dayLabel, restEnds } from '../lib/time';
import type { ConversationDetail, ConversationRow, SearchHit } from '../lib/types';

/** "inbox", "held", "done", or an account id. */
type Filter = string;

const asksPermission = (r: ConversationRow) => r.approval?.status === 'pending';
const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();

export function Window({ initial = null }: { initial?: string | null }) {
  const { api, t, now, lang, when } = useApp();
  const { snapshot, failed, refresh } = useSnapshot();
  const triage = useTriage();
  const [managing, setManaging] = useState(false);
  const native = api.manageSource && snapshot?.sources.every((source) => source.accountId.startsWith('live-'));
  const es = lang === 'es';
  const root = useRef<HTMLElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const [filter, setFilter] = useState<Filter>('inbox');
  const [q, setQ] = useState('');
  const onboarding = native && snapshot?.sources.length === 0 && !failed && !q.trim();
  const [hits, setHits] = useState<SearchHit[] | null>(null);
  // undefined: nobody chose yet, so the first conversation of the list shows.
  const [cur, setCur] = useState<string | null | undefined>(initial ?? undefined);
  const { drafts, updateDraft } = useDrafts(snapshot);
  const [detail, setDetail] = useState<ConversationDetail | null>(null);

  const open = snapshot?.groups.flatMap((g) => g.rows.filter((r) => r.state === 'open')) ?? [];
  const held = snapshot?.held ?? [];
  const settled = snapshot?.done ?? [];
  const known = new Map([...settled, ...held, ...open].map((r) => [r.id, r]));
  const rowsFor = (f: Filter) =>
    f === 'inbox' ? open : f === 'held' ? held : f === 'done' ? settled : open.filter((r) => r.accountId === f);
  const searching = q.trim() !== '';
  const found = searching ? hits : null;
  const ids = searching ? (found ?? []).map((h) => h.conversationId) : rowsFor(filter).map((r) => r.id);
  const current = cur === undefined ? (ids[0] ?? null) : cur;
  const shown = current && ids.includes(current) && detail?.row.id === current ? detail : null;

  // Search as the person types, one result per conversation.
  useEffect(() => {
    const query = q.trim();
    if (!query) return;
    let live = true;
    const id = setTimeout(() => {
      api.search(query, 50).then(
        (res) => {
          if (!live) return;
          const seen = new Set<string>();
          const unique = res.filter((h) => !seen.has(h.conversationId) && !!seen.add(h.conversationId));
          setHits(unique);
          setCur((c) => (c && unique.some((h) => h.conversationId === c) ? c : (unique[0]?.conversationId ?? null)));
        },
        () => live && setHits([]),
      );
    }, 120);
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [api, q, snapshot]);

  // The whole conversation, again on every change the core reports.
  useEffect(() => {
    if (!current) return;
    let live = true;
    api.conversation(current).then(
      (d) => live && setDetail(d),
      () => live && setDetail(null),
    );
    return () => {
      live = false;
    };
  }, [api, current, snapshot]);

  // The panel and the menu can ask the window for one conversation.
  const reveal = useEffectEvent((id: string) => {
    setQ('');
    setFilter(held.some((r) => r.id === id) ? 'held' : settled.some((r) => r.id === id) ? 'done' : 'inbox');
    setCur(id);
  });
  useEffect(() => api.onOpenConversation((id) => reveal(id)), [api]);

  const choose = (f: Filter) => {
    setFilter(f);
    setQ('');
    const list = rowsFor(f);
    setCur((c) => (c && list.some((r) => r.id === c) ? c : (list[0]?.id ?? null)));
  };
  /** After done or snooze the conversation leaves the list, and the next one shows. */
  const moveOn = (id: string) => {
    if (searching || filter === 'done') return;
    const i = ids.indexOf(id);
    const next = i < 0 ? null : (ids[i + 1] ?? ids[i - 1] ?? null);
    setCur((c) => ((c === undefined ? (ids[0] ?? null) : c) === id ? next : c));
  };
  const done = (r: ConversationRow) => {
    moveOn(r.id);
    void triage.done(r);
  };
  const snooze = (r: ConversationRow) => {
    moveOn(r.id);
    void triage.snooze(r);
  };
  const send = (r: ConversationRow, text: string) =>
    void triage.reply(r, text).then((ok) => ok && updateDraft(r, ''));
  const reopen = (r: ConversationRow) =>
    void triage.run(r.id, async () => {
      await api.reopen(r.id);
      setFilter('inbox');
      setQ('');
      setCur(r.id);
      triage.setLast(null);
      return null;
    });
  const undo = async () => {
    const l = triage.last;
    if (!l?.undo) return;
    triage.setLast(null);
    try {
      await l.undo();
      if (l.id) {
        setFilter('inbox');
        setQ('');
        setCur(l.id);
      }
    } catch {
      triage.setLast({ text: t.failed });
    }
  };
  const retry = () => void triage.last?.retry?.().catch(() => triage.setLast({ text: t.failed }));

  useKeys(root, (e) => {
    if (managing) return;
    if (command(e) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      search.current?.focus();
      search.current?.select();
      return;
    }
    if (e.key === 'Escape' && e.target === search.current) {
      setQ('');
      search.current?.blur();
      return;
    }
    const k = plainKey(e);
    if (!k || !'jkres'.includes(k) || typing(e)) return;
    e.preventDefault();
    const i = current ? ids.indexOf(current) : -1;
    if (k === 'j' || k === 'k') {
      const next = ids[i < 0 ? 0 : Math.max(0, Math.min(ids.length - 1, i + (k === 'j' ? 1 : -1)))];
      if (next) setCur(next);
      return;
    }
    const row = shown?.row;
    if (!row || row.state !== 'open' || asksPermission(row)) return;
    if (k === 'e') done(row);
    else if (k === 's') snooze(row);
    else root.current?.querySelector<HTMLTextAreaElement>('.conv textarea')?.focus();
  });

  // Keep the current line in view while the keyboard walks.
  useEffect(() => {
    if (!current || !root.current) return;
    const el = [...root.current.querySelectorAll<HTMLElement>('.list [data-id]')].find((n) => n.dataset.id === current);
    el?.scrollIntoView?.({ block: 'nearest' });
  }, [current]);

  const stamp = (iso: string) => {
    const d = new Date(iso);
    return sameDay(d, now) ? clock(d, lang) : t.at(dayLabel(d, now, lang, t), clock(d, lang), d.getHours());
  };
  const side = (key: Filter, lead: ReactNode, label: string, n: number) => (
    <button type="button" key={key} aria-pressed={filter === key && !searching} onClick={() => choose(key)}>
      <span className="slot">{lead}</span>
      {label}
      {n > 0 && <em>{n}</em>}
    </button>
  );
  const row = (r: ConversationRow) => <Row key={r.id} row={r} current={current === r.id} onSelect={() => setCur(r.id)} />;
  const mood = snapshot?.moment === 'rest' ? 'night' : snapshot?.moment === 'close' ? 'dusk' : 'day';

  let list: ReactNode = null;
  // Nothing read yet and the core does not answer: say so, never "all clear".
  if (!snapshot && failed) {
    list = (
      <div className="empty clear">
        <h2>{t.unreadable}</h2>
        <p>{t.unreadableHint}</p>
        <button type="button" className="btn" onClick={() => void refresh()}>
          {t.retry}
        </button>
      </div>
    );
  } else if (searching) {
    if (found)
      list = found.length ? (
        found.map((h) => (
          <HitRow
            key={h.conversationId}
            hit={h}
            lamp={known.get(h.conversationId)?.lamp ?? 'off'}
            current={current === h.conversationId}
            onSelect={() => setCur(h.conversationId)}
          />
        ))
      ) : (
        <p className="empty">{t.noMatch}</p>
      );
  } else if (snapshot && filter === 'inbox') {
    list = open.length ? (
      snapshot.groups.map((g) => {
        const rows = g.rows.filter((r) => r.state === 'open');
        return rows.length ? (
          <section key={g.kind}>
            <h3 className="ghead">
              {t.group[g.kind]}
              <span>{rows.length}</span>
            </h3>
            {rows.map(row)}
          </section>
        ) : null;
      })
    ) : (
      <div className="empty clear">
        <Scene mood={mood} />
        <h2>{t.allClear}</h2>
        <p>{t.nothingNeedsYou}</p>
      </div>
    );
  } else if (snapshot) {
    const rows = rowsFor(filter);
    list = rows.length ? rows.map(row) : <p className="empty">{t.nothingHere}</p>;
  }

  let conv: ReactNode;
  if (!current || !ids.includes(current)) conv = <p className="none">{t.noneSelected}</p>;
  else if (!shown) conv = null;
  else {
    const r = shown.row;
    const answer = <Approval row={r} busy={triage.busy.has(r.id)} onAnswer={(d) => void triage.answer(r, d)} />;
    let end: ReactNode;
    if (asksPermission(r)) end = answer;
    else if (r.state === 'open')
      end = (
        <>
          {r.approval && answer}
          <Reply
            row={r}
            draft={drafts[r.id]?.text ?? ''}
            busy={triage.busy.has(r.id)}
            onDraft={(text) => updateDraft(r, text)}
            onSend={(text) => send(r, text)}
            onDone={() => done(r)}
            onSnooze={() => snooze(r)}
          />
        </>
      );
    else {
      const later = r.state === 'snoozed';
      end = (
        <div className="acts">
          <span className="state">
            <Icon name={later ? 'later' : 'done'} />
            {later && r.snoozedUntil ? t.snoozedUntil(when(r.snoozedUntil)) : t.doneLabel}
          </span>
          <button type="button" className="link" disabled={triage.busy.has(r.id)} onClick={() => reopen(r)}>
            {later ? t.bringNow : t.reopen}
          </button>
        </div>
      );
    }
    conv = (
      <>
        <div>
          <h2>{r.channel ?? r.title}</h2>
          <p className="meta">
            {t.source(r.source)}
            {r.channel ? ` · ${r.title}` : ''}
          </p>
        </div>
        <p className="why">{t.whyHere(t.reason(r.reason))}</p>
        {shown.messages.map((m) => (
          <div className="msg" key={m.id}>
            <b>{m.fromMe ? t.you : m.author}</b>
            <span className="meta">{stamp(m.sentAt)}</span>
            <p>{m.text}</p>
            {m.fromMe && m.outbox && m.outbox !== 'sent' && (
              <p className="meta out">
                {t.outbox(m.outbox)}
                {m.outbox === 'unconfirmed' && `. ${t.unconfirmedHint}`}
                {m.outbox === 'failed' && (
                  <button type="button" className="link" onClick={() => void api.retrySend(m.id).catch(() => triage.setLast({ text: t.failed }))}>
                    {t.retry}
                  </button>
                )}
              </p>
            )}
          </div>
        ))}
        <div className="end">{end}</div>
      </>
    );
  }

  return (
    <main ref={root} className="app win">
      <header className="bar" data-tauri-drag-region>
        <div className="find">
          <input
            ref={search}
            type="search"
            value={q}
            aria-label={t.searchLabel}
            aria-keyshortcuts={SEARCH_ARIA}
            placeholder={t.searchPlaceholder}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => setQ(e.target.value)}
          />
          <span className="key" aria-hidden="true">
            {SEARCH_KEY}
          </span>
        </div>
      </header>
      <div className="cols">
        <nav className="side" aria-label={t.filtersLabel}>
          {side('inbox', <Icon name="inbox" />, t.inbox, open.length)}
          {side('held', <Icon name="later" />, t.held, held.length)}
          {side('done', <Icon name="done" />, t.doneFilter, settled.length)}
          <h3>{t.sources}</h3>
          {snapshot?.sources.map((s) => side(s.accountId, <i className={s.lit ? 'lamp on' : 'lamp'} />, s.name, s.open))}
          {native && (
            <button type="button" onClick={() => setManaging(true)}>
              <span className="slot" aria-hidden="true">+</span>
              {es ? 'Conexiones' : 'Connections'}
            </button>
          )}
          {snapshot?.moment === 'rest' && (
            <p className="resting">
              <Icon name="moon" />
              {t.restingUntil(dayLabel(restEnds(now), now, lang, t))}
            </p>
          )}
        </nav>
        <div className="listcol">
          <div className="list" role="region" aria-label={t.listLabel}>
            {onboarding ? (
              <div className="empty">
                <Scene mood="day" arriving />
                <h2>{es ? 'Tu primera conexión' : 'Your first connection'}</h2>
                <p>{es ? 'Añade Gmail, Slack, Google Chat o Teams, o empieza un chat con OpenAI o Claude.' : 'Add Gmail, Slack, Google Chat or Teams, or start a chat with OpenAI or Claude.'}</p>
                <button type="button" className="btn p" onClick={() => setManaging(true)}>
                  {es ? 'Conectar fuente' : 'Connect a source'}
                </button>
              </div>
            ) : list}
          </div>
          <Foot last={triage.last} onUndo={() => void undo()} onRetry={retry}>
            {snapshot && failed && (
              <>
                {t.notUpdated}
                <button type="button" className="link" onClick={() => void refresh()}>
                  {t.retry}
                </button>
              </>
            )}
          </Foot>
        </div>
        <section className="conv" aria-label={shown ? (shown.row.channel ?? shown.row.title) : undefined}>
          {onboarding ? <p className="none">{es ? 'Aquí verás la conversación que elijas.' : 'Your selected conversation will appear here.'}</p> : conv}
        </section>
      </div>
      {managing && api.manageSource && snapshot && (
        <Connections
          manage={api.manageSource}
          accounts={snapshot.sources.map((s) => s.accountId)}
          selected={filter}
          onClose={() => setManaging(false)}
          onFinish={(id) => {
            setManaging(false);
            setQ('');
            setHits(null);
            setDetail(null);
            setCur(undefined);
            setFilter(id ?? 'inbox');
            if (!id) triage.setLast(null);
            void refresh();
          }}
        />
      )}
    </main>
  );
}
