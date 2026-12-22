// SPDX-License-Identifier: GPL-3.0-or-later
// The full window: filters and sources on the left, the list in the middle, the whole
// conversation on the right. It follows docs/boceto.html.

import { useEffect, useEffectEvent, useRef, useState, type ReactNode } from 'react';
import { Agents, type Desk } from '../components/Agents';
import { Connections } from '../components/Connections';
import { Approval } from '../components/Approval';
import { Foot } from '../components/Foot';
import { Icon } from '../components/Icons';
import { Reply, type Go } from '../components/Reply';
import { HitRow, Row } from '../components/Row';
import { Scene } from '../components/Scene';
import { Face, Sielio } from '../components/Sielio';
import { AGENTS, answering, isOver, isSession, useOrigin, useTriage } from '../lib/actions';
import type { Person } from '../lib/api';
import { useApp, useDrafts, useSnapshot } from '../lib/app';
import { command, plainKey, SEARCH_ARIA, SEARCH_KEY, typing, useKeys } from '../lib/keys';
import { clock, dayLabel, restEnds } from '../lib/time';
import type { ConversationDetail, ConversationRow, MessageView, SearchHit } from '../lib/types';

/** "inbox", "held", "done", an account id, or `AGENT` and the name of an agent. */
type Filter = string;
const AGENT = 'agent:';

const asksPermission = (r: ConversationRow) => r.approval?.status === 'pending';
const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();

export function Window({ initial = null }: { initial?: string | null }) {
  const { api, t, now, lang, when } = useApp();
  const { snapshot, failed, refresh } = useSnapshot();
  const triage = useTriage(snapshot?.sources);
  const [agents,showAgents]=useState(false);
  const desk = useRef<Desk>(null);
  /** The connections dialog is open, on this source when it is one. */
  const [managing, setManaging] = useState<string | null>(null);
  const [person, setPerson] = useState<Person | null>(null);
  const [greeting, setGreeting] = useState(false);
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
  const entry = open.filter((r) => !isOver(r));
  const held = snapshot?.held ?? [];
  const settled = snapshot?.done ?? [];
  const known = new Map([...settled, ...held, ...open].map((r) => [r.id, r]));
  const rowsFor = (f: Filter) =>
    f === 'inbox'
      ? entry
      : f === 'held'
        ? held
        : f === 'done'
          ? settled
          : f.startsWith(AGENT)
            ? open.filter((r) => r.source === 'agent' && AGENT + r.title === f)
            : open.filter((r) => r.accountId === f);
  // People look for Codex or Claude Code, not for the app that runs them. An agent keeps its line
  // while it has threads anywhere, so the line does not leave from under the pointer.
  const workers = [...new Set([...known.values()].filter((r) => r.source === 'agent').map((r) => r.title))].sort();
  const reading = snapshot?.sources.find((s) => s.accountId === AGENTS);
  const searching = q.trim() !== '';
  const found = searching ? hits : null;
  const ids = searching ? (found ?? []).map((h) => h.conversationId) : rowsFor(filter).map((r) => r.id);
  const current = cur === undefined ? (ids[0] ?? null) : cur;
  const shown = current && ids.includes(current) && detail?.row.id === current ? detail : null;

  const origin = useOrigin(shown?.row);
  const goOn = (r: ConversationRow): Go | undefined => {
    const app = origin?.app;
    if (app) return { label: t.openApp(app), run: () => void triage.openApp(r, app) };
    if (!origin?.resume) return undefined;
    const run = () => {
      desk.current?.resume(r);
      showAgents(true);
    };
    return { label: t.resumeHere, run };
  };

  useEffect(() => void api.sielio?.('read').then(setPerson, () => {}), [api]);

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
  const isAway = (id: string) => open.some((r) => r.id === id && isOver(r));
  const show = (id: string) => {
    showAgents(false);
    setQ('');
    setFilter(held.some((r) => r.id === id) ? 'held' : settled.some((r) => r.id === id) ? 'done' : isAway(id) ? AGENT + known.get(id)!.title : 'inbox');
    setCur(id);
  };
  const reveal = useEffectEvent(show);
  useEffect(() => api.onOpenConversation((id) => reveal(id)), [api]);

  const choose = (f: Filter) => {
    showAgents(false);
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
    if (managing || greeting || agents) return;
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
    if (!k || !'jkreso'.includes(k) || typing(e)) return;
    e.preventDefault();
    const i = current ? ids.indexOf(current) : -1;
    if (k === 'j' || k === 'k') {
      const next = ids[i < 0 ? 0 : Math.max(0, Math.min(ids.length - 1, i + (k === 'j' ? 1 : -1)))];
      if (next) setCur(next);
      return;
    }
    const row = shown?.row;
    if (k === 'o') {
      if (row) goOn(row)?.run();
      return;
    }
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

  /** What else to know about a message that is not there yet. */
  const why = (m: MessageView, r: ConversationRow) =>
    m.outbox === 'unconfirmed' ? (isSession(r) ? t.unsureHint : t.unconfirmedHint) : m.trouble && t.trouble[m.trouble];
  const stamp = (iso: string) => {
    const d = new Date(iso);
    return sameDay(d, now) ? clock(d, lang) : t.at(dayLabel(d, now, lang, t), clock(d, lang), d.getHours());
  };
  const side = (key: Filter, lead: ReactNode, label: string, n: number) => (
    <button type="button" key={key} aria-pressed={!agents && filter === key && !searching} onClick={() => choose(key)}>
      <span className="slot">{lead}</span>
      {label}
      {n > 0 && <em>{n}</em>}
    </button>
  );
  const row = (r: ConversationRow) => (
    <Row key={r.id} row={r} current={current === r.id} byThread={filter.startsWith(AGENT)} onSelect={() => setCur(r.id)} />
  );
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
    list = entry.length ? (
      snapshot.groups.map((g) => {
        const rows = g.rows.filter((r) => r.state === 'open' && !isOver(r));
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
    const go = goOn(r);
    const answer = <Approval row={r} busy={triage.busy.has(r.id)} onAnswer={(d) => void triage.answer(r, d)} />;
    let end: ReactNode;
    if (asksPermission(r)) end = answer;
    else if (r.state === 'open')
      end = (
        <>
          {r.approval && answer}
          <Reply
            {...answering(r, triage.canReply(r.accountId), origin, t)}
            row={r}
            draft={drafts[r.id]?.text ?? ''}
            busy={triage.busy.has(r.id)}
            onDraft={(text) => updateDraft(r, text)}
            onSend={(text) => send(r, text)}
            onDone={() => done(r)}
            onSnooze={() => snooze(r)}
            go={go}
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
          {go && (
            <button type="button" className="btn" data-key="O" aria-keyshortcuts="O" onClick={go.run}>
              {go.label}
            </button>
          )}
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
        <p className="why">{t.whyHere(isOver(r) ? t.sessionOver : r.agentState === 'working' && !asksPermission(r) ? t.stillWorking : t.reason(r.reason))}</p>
        {shown.messages.map((m) => (
          <div className="msg" key={m.id}>
            <b>{m.fromMe ? t.you : m.author}</b>
            <span className="meta">{stamp(m.sentAt)}</span>
            <p>{m.text}</p>
            {m.fromMe && m.outbox && m.outbox !== 'sent' && (
              <p className="meta out">
                {[t.outbox(m.outbox), why(m, r)].filter(Boolean).join('. ')}
                {(m.outbox === 'failed' || (m.outbox === 'unconfirmed' && isSession(r))) && triage.canReply(r.accountId) && (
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
            onChange={(e) => {showAgents(false);setQ(e.target.value)}}
          />
          <span className="key" aria-hidden="true">
            {SEARCH_KEY}
          </span>
        </div>
      </header>
      <div className="cols">
        <nav className="side" aria-label={t.filtersLabel}>
          {side('inbox', <Icon name="inbox" />, t.inbox, entry.length)}
          {side('held', <Icon name="later" />, t.held, held.length)}
          {side('done', <Icon name="done" />, t.doneFilter, settled.length)}
          {native && api.agentClients && <button type="button" aria-pressed={agents} onClick={()=>showAgents(true)}>
            <span className="slot"><Icon name="agent" /></span>{es?'Hilos de agentes':'Agent threads'}
          </button>}
          <h3>{t.sources}</h3>
          {snapshot?.sources
            .filter((s) => s.source !== 'agent')
            .map((s) => side(s.accountId, <i className={s.lit ? 'lamp on' : 'lamp'} />, s.name, s.open))}
          {workers.map((name) => {
            const rows = rowsFor(AGENT + name);
            const lit = rows.some((r) => r.lamp === 'on');
            return side(AGENT + name, <i className={lit ? 'lamp on' : 'lamp'} />, name, rows.length);
          })}
          {native && (
            <button type="button" onClick={() => setManaging(filter.startsWith(AGENT) ? AGENTS : filter)}>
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
          {native && api.sielio && (
            <button
              type="button"
              className="me"
              title={person?.email}
              aria-label={person ? `${es ? 'Cuenta de Sielio' : 'Sielio account'}, ${person.name}` : es ? 'Crear cuenta de Sielio' : 'Create account for Sielio'}
              onClick={() => setGreeting(true)}
            >
              <Face person={person} />
              <span>{person?.name ?? (es ? 'Crear cuenta' : 'Create account')}</span>
            </button>
          )}
        </nav>
        {native && api.agentClients && <Agents
          ref={desk}
          visible={agents}
          sessions={reading ? open.filter(isSession) : null}
          late={reading?.status === 'offline'}
          onConnect={() => setManaging(AGENTS)}
          onRead={show}
        />}
        {!agents && <><div className="listcol">
          <div className="list" role="region" aria-label={t.listLabel}>
            {onboarding ? (
              <div className="empty">
                <Scene mood="day" arriving />
                <h2>{es ? 'Tu primera conexión' : 'Your first connection'}</h2>
                <p>{es ? 'Conecta tu correo y tus chats o abre un hilo con Codex o Claude Code.' : 'Connect your mail and chats or open a thread with Codex or Claude Code.'}</p>
                <button type="button" className="btn p" onClick={() => setManaging(filter)}>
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
          {onboarding ? (api.agentClients ? <div className="agentintro">
            <Icon name="agent" size={28}/><h2>{es?'Hilos de agentes':'Agent threads'}</h2>
            <p className="meta">Codex · Claude Code</p>
            <button className="btn" type="button" onClick={()=>showAgents(true)}>{es?'Abrir agentes':'Open agents'}</button>
          </div> : <p className="none">{es ? 'Aquí verás la conversación que elijas.' : 'Your selected conversation will appear here.'}</p>) : conv}
        </section></>}
      </div>
      {greeting && api.sielio && (
        <Sielio act={api.sielio} person={person} onPerson={setPerson} onClose={() => setGreeting(false)} />
      )}
      {managing && api.manageSource && snapshot && (
        <Connections
          manage={api.manageSource}
          accounts={snapshot.sources.map((s) => s.accountId)}
          expired={snapshot.sources.filter((s) => s.status === 'needsReauth').map((s) => s.accountId)}
          selected={managing}
          onAgents={api.agentClients ? ()=>{setManaging(null);showAgents(true)} : undefined}
          onClose={() => setManaging(null)}
          onFinish={(id) => {
            // Each agent has its own line: connecting them ends in the list of sessions.
            showAgents(id === AGENTS);
            setManaging(null);
            setQ('');
            setHits(null);
            setDetail(null);
            setCur(undefined);
            setFilter(id && id !== AGENTS ? id : 'inbox');
            if (!id) triage.setLast(null);
            void refresh();
          }}
        />
      )}
    </main>
  );
}
