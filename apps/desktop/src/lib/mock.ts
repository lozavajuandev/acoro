// SPDX-License-Identifier: GPL-3.0-or-later
// An in-memory stand-in for the core, with the fictional day of the mockup. It runs the views in a
// plain browser and in tests. Every name and message here is invented.

import type { Api } from './api';
import type {
  ApprovalView,
  ConversationRow,
  CoreEvent,
  GroupKind,
  MessageView,
  Moment,
  Reason,
  SearchHit,
  Snapshot,
  SourceKind,
  SourceLine,
} from './types';
import { isResting, nextWorkday } from './time';

interface Conv {
  id: string;
  kind: GroupKind;
  source: SourceKind;
  accountId: string;
  title: string;
  channel: string | null;
  reason: Reason;
  isNew?: boolean;
  state: 'open' | 'snoozed' | 'done';
  snoozedUntil: string | null;
  doneAt?: string;
  approval: ApprovalView | null;
  messages: MessageView[];
}

const minutesAgo = (now: number, m: number) => new Date(now - m * 60_000).toISOString();
const fold = (s: string) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

function fictionalDay(now: number): Conv[] {
  let n = 0;
  const msg = (author: string, ago: number, text: string, fromMe = false): MessageView => ({
    id: `m${++n}`,
    author,
    fromMe,
    sentAt: minutesAgo(now, ago),
    text,
    outbox: null,
  });
  const base = { state: 'open' as const, snoozedUntil: null, approval: null };
  return [
    { ...base, id: 'laura', kind: 'needsYou', source: 'mattermost', accountId: 'mm', title: 'Laura Méndez', channel: 'Diseño', reason: 'mention',
      messages: [msg('Laura Méndez', 13, 'Subí la propuesta al canal, con los textos nuevos.'), msg('Laura Méndez', 5, '¿Puedes revisar la propuesta antes de las 4?')] },
    { ...base, id: 'andres', kind: 'needsYou', source: 'mail', accountId: 'mail', title: 'Andrés Ruiz', channel: 'Contrato de arriendo', reason: 'mailToYou',
      messages: [msg('Andrés Ruiz', 22, 'Hola. Te adjunto la versión con los cambios que hablamos. Si estás de acuerdo, la firmamos el lunes.')] },
    { ...base, id: 'camila', kind: 'needsYou', source: 'whatsapp', accountId: 'wa', title: 'Camila Torres', channel: null, reason: 'directMessage',
      messages: [msg('Camila Torres', 64, 'Ya reservé la mesa.'), msg('Camila Torres', 63, '¿Nos vemos a las 7?')] },
    { ...base, id: 'claude', kind: 'agents', source: 'agent', accountId: 'ag', title: 'Claude Code', channel: 'tienda-web', reason: 'approvalPending',
      approval: { id: 'ap1', agent: 'Claude Code', command: 'git push origin arreglo-cobro-duplicado', cwd: '~/proyectos/tienda-web', requestedAt: minutesAgo(now, 2), expiresAt: null, answeredAt: null, status: 'pending' },
      messages: [msg('Claude Code', 2, 'Encontré la causa y la corregí. Las pruebas pasan. Quiero subir la rama para que la revises.')] },
    { ...base, id: 'codex', kind: 'agents', source: 'agent', accountId: 'ag', title: 'Codex', channel: 'api-pedidos', reason: 'agentWaiting',
      messages: [msg('Codex', 8, 'Terminé: las 14 pruebas pasan. ¿Abro el PR?')] },
    { ...base, id: 'valentina', kind: 'rest', source: 'mail', accountId: 'mail', title: 'Valentina Ortiz', channel: 'Consulta sobre el taller', reason: 'newPerson', isNew: true,
      messages: [msg('Valentina Ortiz', 41, 'Hola, vi tu charla y quería preguntarte si el taller de enero tiene cupos.')] },
    { ...base, id: 'brujula', kind: 'rest', source: 'mail', accountId: 'mail', title: 'Revista Brújula', channel: 'Lo mejor de la semana', reason: 'newsletter',
      messages: [msg('Revista Brújula', 95, 'Cinco lecturas para el fin de año, y una receta de pan sin amasar.')] },
    { ...base, id: 'anuncios', kind: 'rest', source: 'mattermost', accountId: 'mm', title: 'Sofía Ramírez', channel: 'Anuncios', reason: 'channelNoMention',
      messages: [msg('Sofía Ramírez', 30, 'Mañana a las 7 hay mantenimiento del servidor de pruebas.')] },
    { ...base, id: 'familia', kind: 'rest', source: 'whatsapp', accountId: 'wa', title: 'Familia', channel: null, reason: 'group',
      messages: [msg('Marta', 50, 'Les mando las fotos del domingo.')] },
  ];
}

const SOURCES: { accountId: string; source: SourceKind; name: string }[] = [
  { accountId: 'mail', source: 'mail', name: 'Correo' },
  { accountId: 'mm', source: 'mattermost', name: 'Mattermost' },
  { accountId: 'wa', source: 'whatsapp', name: 'WhatsApp' },
  { accountId: 'ag', source: 'agent', name: 'Agentes' },
];

export interface MockOptions {
  /** Milliseconds from queued to sending, and from sending to sent. */
  sendDelays?: [number, number];
}

export function createMockApi(clock: () => Date = () => new Date(), options: MockOptions = {}): Api {
  const [toSending, toSent] = options.sendDelays ?? [300, 900];
  const convs = fictionalDay(clock().getTime());
  const listeners = new Set<(e: CoreEvent) => void>();
  const openers = new Set<(id: string) => void>();
  const deferrals = new Map<string, string[]>();
  let override: Moment | null = null;
  let seq = 100;

  const emit = (e: CoreEvent) => listeners.forEach((cb) => cb(e));
  const find = (id: string) => {
    const c = convs.find((x) => x.id === id);
    if (!c) throw new Error(`unknown conversation ${id}`);
    return c;
  };
  const lit = (c: Conv) => c.state === 'open' && c.kind !== 'rest';
  const finish = (c: Conv) => {
    c.state = 'done';
    c.snoozedUntil = null;
    c.doneAt = clock().toISOString();
  };

  function row(c: Conv): ConversationRow {
    const last = c.messages[c.messages.length - 1];
    const pending = [...c.messages].reverse().find((m) => m.outbox && m.outbox !== 'sent');
    return {
      id: c.id,
      accountId: c.accountId,
      source: c.source,
      title: c.title,
      channel: c.channel,
      preview: last.text,
      lastFromMe: last.fromMe,
      lastAt: last.sentAt,
      lamp: c.state === 'snoozed' ? 'hold' : lit(c) ? 'on' : 'off',
      state: c.state,
      snoozedUntil: c.snoozedUntil,
      reason: c.reason,
      agentState: c.source === 'agent' ? 'waiting' : null,
      isNew: !!c.isNew,
      unread: 0,
      approval: c.approval,
      outbox: pending?.outbox ?? null,
    };
  }

  function moment(): Moment {
    if (override) return override;
    const now = clock();
    if (isResting(now)) return 'rest';
    return now.getHours() * 60 + now.getMinutes() >= 17 * 60 + 30 ? 'close' : 'work';
  }

  const byRecent = (a: Conv, b: Conv) => b.messages[b.messages.length - 1].sentAt.localeCompare(a.messages[a.messages.length - 1].sentAt);

  return {
    async snapshot(): Promise<Snapshot> {
      const open = convs.filter((c) => c.state === 'open');
      const group = (kind: GroupKind) => {
        const rows = open.filter((c) => c.kind === kind).sort(byRecent);
        // Approvals first among agents; someone new first among everything else.
        if (kind === 'agents') rows.sort((a, b) => Number(!!b.approval && b.approval.status === 'pending') - Number(!!a.approval && a.approval.status === 'pending'));
        if (kind === 'rest') rows.sort((a, b) => Number(!!b.isNew) - Number(!!a.isNew));
        return { kind, rows: rows.map(row) };
      };
      const sources: SourceLine[] = SOURCES.map((s) => {
        const n = open.filter((c) => c.accountId === s.accountId && c.kind !== 'rest').length;
        return { ...s, canReply: true, status: 'connected', open: n, lit: n > 0 };
      });
      return {
        generatedAt: clock().toISOString(),
        moment: moment(),
        groups: [group('needsYou'), group('agents'), group('rest')],
        held: convs
          .filter((c) => c.state === 'snoozed')
          .sort((a, b) => (a.snoozedUntil ?? '').localeCompare(b.snoozedUntil ?? ''))
          .map(row),
        done: convs
          .filter((c) => c.state === 'done')
          .sort((a, b) => (b.doneAt ?? '').localeCompare(a.doneAt ?? ''))
          .map(row),
        sources,
        waiting: convs.filter(lit).length,
      };
    },
    async conversation(id) {
      const c = find(id);
      return { row: row(c), messages: c.messages.map((m) => ({ ...m })) };
    },
    async reply(id, text) {
      const c = find(id);
      const m: MessageView = { id: `m${++seq}`, author: '', fromMe: true, sentAt: clock().toISOString(), text, outbox: 'queued' };
      c.messages.push(m);
      emit({ type: 'outboxChanged', conversationId: id });
      emit({ type: 'inboxChanged' });
      setTimeout(() => {
        m.outbox = 'sending';
        emit({ type: 'outboxChanged', conversationId: id });
      }, toSending);
      setTimeout(() => {
        m.outbox = 'sent';
        // An answered conversation no longer needs you.
        if (c.state === 'open') finish(c);
        emit({ type: 'outboxChanged', conversationId: id });
        emit({ type: 'inboxChanged' });
      }, toSending + toSent);
      return { ...m };
    },
    async done(id) {
      finish(find(id));
      emit({ type: 'inboxChanged' });
    },
    async snooze(id, until) {
      const c = find(id);
      c.state = 'snoozed';
      c.snoozedUntil = until;
      emit({ type: 'inboxChanged' });
    },
    async reopen(id) {
      const c = find(id);
      c.state = 'open';
      c.snoozedUntil = null;
      emit({ type: 'inboxChanged' });
    },
    async respondApproval(approvalId, decision) {
      const c = convs.find((x) => x.approval?.id === approvalId);
      if (!c?.approval) throw new Error(`unknown approval ${approvalId}`);
      if (c.approval.status !== 'pending') return c.approval;
      c.approval = { ...c.approval, status: decision === 'once' ? 'approved' : 'rejected', answeredAt: clock().toISOString() };
      c.messages.push({
        id: `m${++seq}`,
        author: c.title,
        fromMe: false,
        sentAt: clock().toISOString(),
        text: decision === 'once' ? 'Sigue trabajando.' : 'Recibió tu rechazo.',
        outbox: null,
      });
      finish(c);
      emit({ type: 'inboxChanged' });
      return c.approval;
    },
    async retrySend(messageId) {
      for (const c of convs) {
        const m = c.messages.find((x) => x.id === messageId);
        if (m && m.outbox === 'failed') {
          m.outbox = 'sent';
          emit({ type: 'outboxChanged', conversationId: c.id });
        }
      }
    },
    async search(query, limit = 50) {
      const q = fold(query.trim());
      if (!q) return [];
      const hits: SearchHit[] = [];
      for (const c of convs) {
        for (const m of c.messages) {
          const at = fold(m.text).indexOf(q);
          if (at < 0 && !fold(`${c.title} ${c.channel ?? ''}`).includes(q)) continue;
          const snippet = at < 0 ? m.text : `${m.text.slice(0, at)}\u0002${m.text.slice(at, at + q.length)}\u0003${m.text.slice(at + q.length)}`;
          hits.push({ conversationId: c.id, messageId: m.id, title: c.title, source: c.source, snippet, sentAt: m.sentAt });
        }
      }
      return hits.slice(0, limit);
    },
    async deferRestOfDay() {
      const until = nextWorkday(clock()).toISOString();
      const moved = convs.filter((c) => c.state === 'open' && c.kind !== 'rest' && !(c.approval && c.approval.status === 'pending'));
      moved.forEach((c) => {
        c.state = 'snoozed';
        c.snoozedUntil = until;
      });
      const undo = `d${++seq}`;
      deferrals.set(undo, moved.map((c) => c.id));
      emit({ type: 'inboxChanged' });
      return { count: moved.length, until, undo };
    },
    async undoDefer(token) {
      for (const id of deferrals.get(token) ?? []) {
        const c = find(id);
        c.state = 'open';
        c.snoozedUntil = null;
      }
      deferrals.delete(token);
      emit({ type: 'inboxChanged' });
    },
    onChange(cb) {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    async locale() {
      return typeof navigator !== 'undefined' ? navigator.language : null;
    },
    onOpenConversation(cb) {
      openers.add(cb);
      return () => openers.delete(cb);
    },
    // In the browser preview the window sits next to the panel, so opening it selects the conversation.
    async openWindow(id) {
      if (id) openers.forEach((cb) => cb(id));
    },
    async hidePanel() {},
    async fitPanel() {},
    onPanelShown() {
      return () => {};
    },
    async panelPainted() {},
    async setMomentOverride(m) {
      override = m;
      emit({ type: 'inboxChanged' });
    },
  };
}
