// SPDX-License-Identifier: GPL-3.0-or-later
// The menu bar panel: who is waiting, a reply in the same line, and the calm moments of the day.
// It follows docs/boceto.html.

import { Fragment, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Approval } from '../components/Approval';
import { Foot } from '../components/Foot';
import { Reply, type Go } from '../components/Reply';
import { Row } from '../components/Row';
import { Scene } from '../components/Scene';
import { answering, isOver, useOrigin, useTriage } from '../lib/actions';
import { reducedMotion, useApp, useDrafts, useSnapshot } from '../lib/app';
import type { RestCounts } from '../lib/i18n';
import { command, plainKey, typing, useKeys } from '../lib/keys';
import { dayLabel, nextWorkday, restEnds, weekendAhead } from '../lib/time';
import type { ConnectionStatus, ConversationRow, GroupKind, SourceLine } from '../lib/types';

const asksPermission = (r: ConversationRow) => r.approval?.status === 'pending';

// The worst connection problem speaks first.
const TROUBLE: Exclude<ConnectionStatus, 'connected'>[] = ['needsReauth', 'offline', 'reconnecting', 'connecting'];

export function Panel({ standalone = false }: { standalone?: boolean }) {
  const { api, t, now, lang, when } = useApp();
  const { snapshot, failed, refresh } = useSnapshot();
  const triage = useTriage(snapshot?.sources);
  const root = useRef<HTMLElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const foot = useRef<HTMLDivElement>(null);
  // undefined: nobody chose yet, so the first line opens during the workday.
  const [sel, setSel] = useState<string | null | undefined>(undefined);
  const { drafts, updateDraft } = useDrafts(snapshot);
  const [peek, setPeek] = useState(false);
  const [closing, setClosing] = useState(true);
  const [moved, setMoved] = useState(false);

  const moment = snapshot?.moment ?? 'work';
  const open = (kind: GroupKind) => snapshot?.groups.find((g) => g.kind === kind)?.rows.filter((r) => r.state === 'open' && !isOver(r)) ?? [];
  const needs = open('needsYou');
  const agents = open('agents');
  const rest = open('rest');
  // An agent in the middle of its turn has a line, but it does not wait for anyone.
  const waiting = agents.filter((r) => r.lamp === 'on').length;
  const total = needs.length + waiting;
  const movable = [...needs, ...agents].filter((r) => !asksPermission(r));
  const resting = moment === 'rest' && !peek;
  const closeCard = moment === 'close' && closing && movable.length > 0;
  const newcomers = rest.filter((r) => r.isNew);
  const others = rest.filter((r) => !r.isNew);
  // The lines the keyboard walks. A permission is never one of them.
  const lines = resting || closeCard ? [] : [...needs, ...agents, ...newcomers].filter((r) => !asksPermission(r));
  // During the workday the first line that needs you opens by itself; someone new never does.
  const first = moment === 'work' ? (lines.find((r) => !r.isNew)?.id ?? null) : null;
  const selected = sel === undefined ? first : sel;

  // Only the app that runs a session opens from here: a terminal needs the window.
  const origin = useOrigin(lines.find((r) => r.id === selected));
  const appOf = (r: ConversationRow): Go | undefined => {
    const app = r.id === selected && origin?.app;
    return app ? { label: t.openApp(app), run: () => void triage.openApp(r, app) } : undefined;
  };

  // A new moment of the day starts clean.
  const [seenMoment, setSeenMoment] = useState(moment);
  if (moment !== seenMoment) {
    setSeenMoment(moment);
    setPeek(false);
    setClosing(true);
    setMoved(false);
    setSel(undefined);
    triage.setLast(null);
  }
  // The last lamp going out brings the landscape back with one slow arrival.
  const [seenTotal, setSeenTotal] = useState<number | null>(null);
  const [arriving, setArriving] = useState(false);
  if (snapshot && total !== seenTotal) {
    setSeenTotal(total);
    setArriving(seenTotal !== null && seenTotal > 0 && total === 0 && moment !== 'rest' && !reducedMotion());
  }

  /** After acting on the open line, the next one opens. */
  const moveOn = (id: string) => {
    const i = lines.findIndex((r) => r.id === id);
    const next = i < 0 ? null : (lines[i + 1] ?? lines[i - 1] ?? null);
    setSel((cur) => ((cur === undefined ? first : cur) === id ? (next?.id ?? null) : cur));
  };
  const done = (r: ConversationRow) => {
    moveOn(r.id);
    void triage.done(r);
  };
  const snooze = (r: ConversationRow) => {
    moveOn(r.id);
    void triage.snooze(r);
  };
  const send = (r: ConversationRow, text: string) => {
    moveOn(r.id);
    // The draft stays until the core has the reply in its outbox.
    void triage.reply(r, text).then((ok) => ok && updateDraft(r, ''));
  };
  const defer = () =>
    void triage.run('defer', async () => {
      const res = await api.deferRestOfDay();
      setMoved(true);
      setClosing(false);
      setSel(null);
      return {
        text: t.deferred(res.count, when(res.until)),
        undo: async () => {
          await api.undoDefer(res.undo);
          setMoved(false);
          setClosing(true);
        },
      };
    });
  const undo = async () => {
    const l = triage.last;
    if (!l?.undo) return;
    triage.setLast(null);
    try {
      await l.undo();
      if (l.id) setSel(l.id);
    } catch {
      triage.setLast({ text: t.failed });
    }
  };
  const retry = () => void triage.last?.retry?.().catch(() => triage.setLast({ text: t.failed }));

  useKeys(root, (e) => {
    if (e.key === 'Escape') {
      if (typing(e)) (e.target as HTMLElement).blur();
      else void api.hidePanel();
      return;
    }
    if (command(e) && e.key.toLowerCase() === 'o') {
      e.preventDefault();
      void api.openWindow(selected ?? undefined);
      return;
    }
    const k = plainKey(e);
    if (!k || !'jkreso'.includes(k) || typing(e) || !lines.length) return;
    e.preventDefault();
    const i = lines.findIndex((r) => r.id === selected);
    if (k === 'j' || k === 'k') {
      const to = i < 0 ? 0 : Math.max(0, Math.min(lines.length - 1, i + (k === 'j' ? 1 : -1)));
      setSel(lines[to].id);
      return;
    }
    const cur = lines[i];
    if (!cur) return;
    if (k === 'e') done(cur);
    else if (k === 's') snooze(cur);
    else if (k === 'o') appOf(cur)?.run();
    else root.current?.querySelector<HTMLTextAreaElement>('.open textarea')?.focus();
  });

  // Keep the open line in view while the keyboard walks.
  useEffect(() => {
    if (!selected || !root.current) return;
    const el = [...root.current.querySelectorAll<HTMLElement>('[data-id]')].find((n) => n.dataset.id === selected);
    el?.scrollIntoView?.({ block: 'nearest' });
  }, [selected]);

  // The panel window takes the height of what it shows; the shell caps it to the screen.
  useLayoutEffect(() => {
    const body = content.current;
    const bottom = foot.current;
    if (standalone || !body || !bottom || typeof ResizeObserver === 'undefined') return;
    let last = 0;
    const fit = () => {
      const h = Math.ceil(body.scrollHeight + bottom.offsetHeight + 2);
      if (h !== last) {
        last = h;
        void api.fitPanel(h);
      }
    };
    const watch = new ResizeObserver(fit);
    watch.observe(body);
    watch.observe(bottom);
    fit();
    return () => watch.disconnect();
  }, [api, standalone]);

  // Each time the panel opens: read the inbox again, and tell the shell once it painted, so the
  // opening time can be measured.
  useEffect(() => {
    if (standalone) return;
    return api.onPanelShown(() => {
      void refresh();
      requestAnimationFrame(() => requestAnimationFrame(() => void api.panelPainted()));
    });
  }, [api, refresh, standalone]);

  const sourcesLine = (sources: SourceLine[]) => {
    for (const status of TROUBLE) {
      const hit = sources.filter((s) => s.status === status);
      if (hit.length) return t.sourceStatus(status, t.list(hit.map((s) => s.name)));
    }
    return t.connected(sources.length);
  };

  const line = (r: ConversationRow) => {
    const asks = asksPermission(r);
    const isOpen = asks || selected === r.id;
    return (
      <Fragment key={r.id}>
        <Row row={r} expanded={isOpen} onSelect={() => setSel(r.id)} />
        {isOpen && (
          <div className="open">
            {asks ? (
              <Approval row={r} busy={triage.busy.has(r.id)} onAnswer={(d) => void triage.answer(r, d)} />
            ) : (
              <Reply
                {...answering(r, triage.canReply(r.accountId), r.id === selected ? origin : null, t)}
                row={r}
                draft={drafts[r.id]?.text ?? ''}
                busy={triage.busy.has(r.id)}
                onDraft={(text) => updateDraft(r, text)}
                onSend={(text) => send(r, text)}
                onDone={() => done(r)}
                onSnooze={() => snooze(r)}
                go={appOf(r)}
              />
            )}
          </div>
        )}
      </Fragment>
    );
  };

  let body: ReactNode = null;
  let status: ReactNode = null;
  // Nothing read yet and the core does not answer: say so, never "all clear".
  if (!snapshot && failed) {
    body = (
      <div className="calm">
        <h2>{t.unreadable}</h2>
        <p>{t.unreadableHint}</p>
        <div className="acts">
          <button type="button" className="btn" onClick={() => void refresh()}>
            {t.retry}
          </button>
        </div>
      </div>
    );
  } else if (api.manageSource && snapshot?.sources.length === 0 && !failed) {
    body = (
      <>
        <Scene mood="day" arriving />
        <div className="calm">
          <h2>Sielio Inbox</h2>
          <p>{lang === 'es' ? 'Conecta tu correo, tus chats de trabajo y tus modelos de IA.' : 'Connect your email, work chats and AI models.'}</p>
          <div className="acts">
            <button type="button" className="btn p" onClick={() => void api.openWindow()}>
              {lang === 'es' ? 'Abrir Inbox' : 'Open Inbox'}
            </button>
          </div>
        </div>
      </>
    );
    status = lang === 'es' ? 'Sin fuentes conectadas' : 'No sources connected';
  } else if (snapshot && resting) {
    const back = restEnds(now);
    body = (
      <>
        <Scene mood="night" />
        <div className="calm">
          <h2>{t.restUntil(when(back.toISOString()))}</h2>
          <p>{t.restQuiet}</p>
          {total > 0 && <p>{t.forLater(dayLabel(back, now, lang, t), needs.length, waiting)}</p>}
          <div className="acts">
            <button type="button" className="link" onClick={() => setPeek(true)}>
              {t.peek}
            </button>
          </div>
        </div>
      </>
    );
    status = t.noAlertsUntil(when(back.toISOString()));
  } else if (snapshot) {
    const workday = nextWorkday(now);
    let head: ReactNode;
    if (closeCard) {
      const held = agents.filter(asksPermission).map((r) => r.approval?.agent ?? r.title);
      head = (
        <>
          <Scene mood="dusk" short />
          <div className="calm">
            <h2>{t.closeTitle}</h2>
            <p>{t.canWait(movable.length, when(workday.toISOString()))}</p>
            {held.length > 0 && <p>{t.approvalsStay(held)}</p>}
            <div className="acts">
              <button type="button" className="btn p" disabled={triage.busy.has('defer')} onClick={defer}>
                {t.moveTo(dayLabel(workday, now, lang, t))}
              </button>
              <button type="button" className="btn" onClick={() => setClosing(false)}>
                {t.reviewNow}
              </button>
            </div>
          </div>
        </>
      );
    } else if (total === 0 || (moment === 'close' && moved)) {
      const dusk = moment === 'close';
      head = (
        <>
          <Scene mood={moment === 'rest' ? 'night' : dusk ? 'dusk' : 'day'} arriving={arriving} />
          <div className={arriving ? 'calm arrive' : 'calm'}>
            <h2>{dusk ? t.leftFor(total === 0, dayLabel(workday, now, lang, t)) : t.allClear}</h2>
            <p>{dusk ? t.goodbye(weekendAhead(now)) : t.nothingNeedsYou}</p>
          </div>
        </>
      );
    } else {
      head = <p className="sum">{t.summary(needs.length, waiting)}</p>;
    }

    const counts: RestCounts = { newsletters: 0, channels: 0, groups: 0, other: 0 };
    for (const r of others) {
      if (r.reason === 'newsletter') counts.newsletters++;
      else if (r.reason === 'channelNoMention') counts.channels++;
      else if (r.reason === 'group') counts.groups++;
      else counts.other++;
    }

    body = (
      <>
        {head}
        {(['needsYou', 'agents'] as const).map((kind) => {
          const items = kind === 'needsYou' ? needs : agents;
          if (!items.length && (total === 0 || moment !== 'work')) return null;
          // At the close everything that can wait fits on one line; only permissions stay as rows.
          const wait = closeCard ? items.filter((r) => !asksPermission(r)) : [];
          return (
            <section className="group" key={kind}>
              <h3 className="ghead">
                {t.group[kind]}
                <span>{items.length}</span>
              </h3>
              {!items.length && <p className="meta pad">{t.nothingPending}</p>}
              {wait.length > 0 && <p className="meta pad">{t.list(wait.map((r) => r.title))}</p>}
              {items.filter((r) => !wait.includes(r)).map(line)}
            </section>
          );
        })}
        <section className="group">
          <h3 className="ghead">
            {t.group.rest}
            <span>{rest.length}</span>
          </h3>
          {newcomers.map(line)}
          {others.length > 0 ? (
            <button type="button" className="meta pad line" onClick={() => void api.openWindow()}>
              <i className="lamp" aria-hidden="true" />
              {t.restSummary(counts)}
            </button>
          ) : (
            !newcomers.length && <p className="meta pad">{t.nothingPending}</p>
          )}
        </section>
      </>
    );
    status =
      moment === 'rest' ? (
        <>
          {t.restingUntil(dayLabel(restEnds(now), now, lang, t))}
          <button type="button" className="link" onClick={() => setPeek(false)}>
            {t.backToRest}
          </button>
        </>
      ) : (
        sourcesLine(snapshot.sources)
      );
  }
  // What shows is the last good read: the person must know it may be old.
  if (snapshot && failed)
    status = (
      <>
        {t.notUpdated}
        <button type="button" className="link" onClick={() => void refresh()}>
          {t.retry}
        </button>
      </>
    );

  return (
    <section ref={root} className={standalone ? 'app panel standalone' : 'app panel'} aria-label={t.panelLabel}>
      <div className="panel-body">
        <div ref={content}>{body}</div>
      </div>
      <Foot ref={foot} last={resting ? null : triage.last} onUndo={() => void undo()} onRetry={retry}>
        {status}
      </Foot>
    </section>
  );
}
