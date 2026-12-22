// SPDX-License-Identifier: GPL-3.0-or-later
// Every user-facing string, in Spanish and English. The English table must match the Spanish keys.

import type { ApprovalStatus, ConnectionStatus, OutboxState, Reason, SourceKind } from './types';

export type Lang = 'es' | 'en';

const ES_WORDS = ['cero', '', 'dos', 'tres', 'cuatro', 'cinco', 'seis', 'siete', 'ocho', 'nueve'];
const EN_WORDS = ['zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine'];

/** "una persona", "dos personas", "12 personas". */
function countEs(n: number, feminine: boolean, one: string, many: string): string {
  const word = n === 1 ? (feminine ? 'una' : 'un') : ES_WORDS[n] || String(n);
  return `${word} ${n === 1 ? one : many}`;
}
function countEn(n: number, one: string, many: string): string {
  return `${EN_WORDS[n] ?? String(n)} ${n === 1 ? one : many}`;
}
export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
/** Spanish contracts "a el" into "al": "al lunes", but "a mañana". */
const al = (when: string) => (when.startsWith('el ') ? `al ${when.slice(3)}` : `a ${when}`);
/** "a las 9:00", but "a la 1:00". */
const aLas = (time: string, hour: number) => `a ${hour === 1 ? 'la' : 'las'} ${time}`;

/** Joins a list as "a, b y c" or "a, b and c". */
function joinEs(items: string[]): string {
  return items.length > 1 ? `${items.slice(0, -1).join(', ')} y ${items[items.length - 1]}` : items.join('');
}
function joinEn(items: string[]): string {
  return items.length > 1 ? `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}` : items.join('');
}

const whoEs = (people: number, agents: number) =>
  joinEs([people ? countEs(people, true, 'persona', 'personas') : '', agents ? countEs(agents, false, 'agente', 'agentes') : ''].filter(Boolean));
const whoEn = (people: number, agents: number) =>
  joinEn([people ? countEn(people, 'person', 'people') : '', agents ? countEn(agents, 'agent', 'agents') : ''].filter(Boolean));

export interface RestCounts {
  newsletters: number;
  channels: number;
  groups: number;
  other: number;
}

const es = {
  panelLabel: 'Panel de Sielio Inbox',
  list: joinEs,
  summary: (people: number, agents: number) => `${cap(whoEs(people, agents))} ${people + agents === 1 ? 'te espera' : 'te esperan'}.`,
  group: { needsYou: 'Te necesitan', agents: 'Agentes', rest: 'Lo demás' } as Record<string, string>,
  nothingPending: 'Nada pendiente.',
  restSummary: (c: RestCounts) =>
    cap(
      joinEs(
        [
          c.newsletters ? countEs(c.newsletters, false, 'boletín', 'boletines') : '',
          c.channels ? countEs(c.channels, false, 'canal sin mención', 'canales sin mención') : '',
          c.groups ? countEs(c.groups, false, 'grupo', 'grupos') : '',
          c.other ? countEs(c.other, true, 'conversación', 'conversaciones') : '',
        ].filter(Boolean),
      ),
    ),
  newTag: 'Nuevo',
  send: 'Enviar',
  done: 'Hecho',
  snooze: 'Posponer',
  replyTo: (name: string) => `Responder a ${name}`,
  allowOnce: 'Permitir una vez',
  reject: 'Rechazar',
  inFolder: (dir: string) => `En ${dir}`,
  approval: (status: ApprovalStatus, at: string, hour: number) =>
    ({
      pending: '',
      approved: at ? `Permitido una vez ${aLas(at, hour)}` : 'Permitido una vez',
      rejected: at ? `Rechazado ${aLas(at, hour)}` : 'Rechazado',
      expired: 'Venció sin respuesta',
      answeredElsewhere: 'Ya se contestó en otra parte',
    })[status],
  connected: (n: number) => `Conectado a ${countEs(n, true, 'fuente', 'fuentes')}`,
  sourceStatus: (status: ConnectionStatus, names: string) =>
    ({
      connected: '',
      connecting: `Conectando con ${names}`,
      reconnecting: `Reconectando con ${names}`,
      offline: `Sin conexión: ${names}`,
      needsReauth: `Hay que volver a entrar en ${names}`,
    })[status],
  doneWho: (name: string) => `Hecho: ${name}`,
  snoozedWho: (name: string, when: string) => `Pospuesto hasta ${when}: ${name}`,
  sendState: (s: OutboxState, name: string) =>
    ({
      queued: `En cola para ${name}`,
      sending: `Enviando a ${name}`,
      sent: `Enviado a ${name}`,
      unconfirmed: `Por confirmar si le llegó a ${name}`,
      failed: `No se envió a ${name}`,
    })[s],
  failed: 'Sielio Inbox no pudo hacerlo. Vuelve a intentarlo.',
  unreadable: 'Sielio Inbox no pudo leer tu bandeja.',
  unreadableHint: 'Tus mensajes siguen en cada fuente.',
  notUpdated: 'No se pudo actualizar la bandeja.',
  allowed: (agent: string) => `Permitido una vez: ${agent} sigue trabajando`,
  rejected: (agent: string) => `Rechazado: ${agent} no ejecutó el comando`,
  deferred: (n: number, when: string) =>
    `${cap(countEs(n, true, 'conversación pasó', 'conversaciones pasaron'))} ${al(when)}.`,
  undo: 'Deshacer',
  allClear: 'Todo al día.',
  nothingNeedsYou: 'Nada te necesita ahora.',
  closeTitle: 'Cierre del día',
  canWait: (n: number, when: string) =>
    `${cap(countEs(n, true, 'conversación puede', 'conversaciones pueden'))} esperar ${al(when)}.`,
  approvalsStay: (agents: string[]) => `El permiso de ${joinEs(agents)} se queda a la vista: vence antes.`,
  moveTo: (day: string) => `Pasar ${al(day)}`,
  reviewNow: 'Revisar ahora',
  leftFor: (everything: boolean, day: string) => `${everything ? 'Todo queda' : 'Lo demás queda'} para ${day}.`,
  goodbye: (weekend: boolean): string => (weekend ? 'Buen fin de semana.' : 'Hasta mañana.'),
  restUntil: (when: string) => `Sielio Inbox descansa hasta ${when}.`,
  restQuiet: 'Hasta entonces no te avisa.',
  forLater: (day: string, people: number, agents: number) => `Para ${day}: ${whoEs(people, agents)}.`,
  peek: 'Ver de todos modos',
  noAlertsUntil: (when: string) => `Sin avisos hasta ${when}`,
  restingUntil: (day: string) => `En descanso hasta ${day}`,
  backToRest: 'Volver al descanso',
  openWindow: 'Abrir la ventana',
  you: 'Tú',
  youPrefix: 'Tú: ',
  working: 'Trabajando',
  stillWorking: 'Un agente trabaja en su turno. Su lámpara se enciende cuando termine.',
  sessionOver: 'La sesión terminó o se detuvo.',
  openApp: (app: string) => `Abrir ${app}`,
  openedApp: (app: string) => `Se abrió ${app}. Busca allí la sesión por su nombre.`,
  noApp: (app: string) => `No encontramos ${app} en este equipo.`,
  answerInApp: (app: string) => `Aquí solo lees la sesión. Se responde en ${app}.`,
  resumeHere: 'Retomar aquí',
  answerThere: 'Aquí solo lees la sesión. Se responde donde está abierta.',
  readOnly: 'Solo lectura. Los cambios quedan en Inbox.',
  toApp: (app: string) => `${app} se lo entrega al agente y le avisa que llegó por una herramienta.`,
  toSession: 'La sesión sigue en segundo plano, en su misma carpeta.',
  toThread: (author: string, channel: string) => `Se publica en ${channel}, en el hilo del último mensaje de ${author}.`,
  /** Why a message did not leave, by the word of the connector. */
  trouble: {
    machine: 'Ese equipo no responde.',
    t3: 'T3 Code no lo recibió. Comprueba que esté abierto.',
    moved: 'El hilo siguió con otra sesión en T3 Code. Respóndele allí.',
    open: 'La sesión está abierta en otra parte. Respóndele allí.',
    asks: 'El agente espera una elección o un permiso. Retoma la sesión para contestarle.',
    command: 'Claude Code toma como orden lo que empieza con / o !. Escríbelo en su terminal.',
    folder: 'Ya no está la carpeta de la sesión.',
    untrusted: 'Claude Code aún no confía en esa carpeta. Ábrela una vez en la terminal.',
    program: 'El agente no lo recibió.',
    gone: 'Lo que respondías ya no está.',
    denied: 'Tu cuenta no puede escribir ahí.',
    auth: 'Hay que volver a entrar en la cuenta.',
    invalid: 'El servidor no lo aceptó.',
    limit: 'El servidor pidió esperar. Sale en un momento.',
    network: 'Sin conexión. Sale cuando vuelva.',
  } as Record<string, string>,
  outbox: (s: OutboxState) =>
    ({ queued: 'En cola', sending: 'Enviando', sent: 'Enviado', unconfirmed: 'Por confirmar', failed: 'No se envió' })[s],
  retry: 'Reintentar',
  unconfirmedHint: 'Sielio Inbox revisa en la fuente si llegó antes de ofrecer otro envío.',
  unsureHint: 'No sabemos si le llegó al agente. Mira la sesión antes de reintentar.',
  reason: (r: Reason) =>
    ({
      directMessage: 'Mensaje directo sin responder.',
      mention: 'Te mencionó en un canal.',
      threadYouFollow: 'Respondió en un hilo donde participas.',
      mailToYou: 'Te escribe directamente y ya le habías respondido antes.',
      approvalPending: 'Un agente espera tu permiso.',
      agentWaiting: 'Un agente terminó su turno y espera respuesta.',
      newsletter: 'Es un boletín.',
      channelNoMention: 'Es un canal donde no te mencionaron.',
      group: 'Es un grupo.',
      newPerson: 'Alguien nuevo te escribió solo a ti.',
      rule: 'Una regla tuya la puso aquí.',
    })[r],
  whyHere: (text: string) => `Por qué está aquí: ${text}`,
  source: (s: SourceKind) =>
    ({
      mattermost: 'Mattermost',
      mail: 'Correo',
      whatsapp: 'WhatsApp',
      agent: 'Agentes',
      model: 'Modelos',
      telegram: 'Telegram',
      slack: 'Slack',
      googleChat: 'Google Chat',
      teams: 'Teams',
      other: 'Otras',
    })[s],
  searchPlaceholder: 'Buscar en todo, con o sin tildes',
  searchLabel: 'Buscar en todo',
  inbox: 'Bandeja',
  held: 'Pospuestas',
  doneFilter: 'Hechas',
  filtersLabel: 'Filtros',
  listLabel: 'Conversaciones',
  sources: 'Fuentes',
  noMatch: 'Nada coincide con esa búsqueda.',
  nothingHere: 'Aquí no hay nada pendiente.',
  noneSelected: 'Ninguna conversación seleccionada.',
  snoozedUntil: (when: string) => `Pospuesta hasta ${when}`,
  doneLabel: 'Hecha',
  bringNow: 'Traer ahora',
  reopen: 'Reabrir',
  ago: { now: 'ahora', min: (n: number) => `${n} min`, h: (n: number) => `${n} h`, yesterday: 'ayer', d: (n: number) => `${n} d` },
  day: { today: 'hoy', tomorrow: 'mañana', on: (weekday: string) => `el ${weekday}`, date: (d: string) => `el ${d}` },
  at: (day: string, time: string, hour: number) => `${day} ${aLas(time, hour)}`,
};

export type Strings = typeof es;

const en: Strings = {
  panelLabel: 'Sielio Inbox panel',
  list: joinEn,
  summary: (people, agents) => `${cap(whoEn(people, agents))} ${people + agents === 1 ? 'is' : 'are'} waiting for you.`,
  group: { needsYou: 'Needs you', agents: 'Agents', rest: 'Everything else' },
  nothingPending: 'Nothing pending.',
  restSummary: (c) =>
    cap(
      joinEn(
        [
          c.newsletters ? countEn(c.newsletters, 'newsletter', 'newsletters') : '',
          c.channels ? countEn(c.channels, 'channel without a mention', 'channels without a mention') : '',
          c.groups ? countEn(c.groups, 'group', 'groups') : '',
          c.other ? countEn(c.other, 'conversation', 'conversations') : '',
        ].filter(Boolean),
      ),
    ),
  newTag: 'New',
  send: 'Send',
  done: 'Done',
  snooze: 'Snooze',
  replyTo: (name) => `Reply to ${name}`,
  allowOnce: 'Allow once',
  reject: 'Reject',
  inFolder: (dir) => `In ${dir}`,
  approval: (status, at) =>
    ({
      pending: '',
      approved: at ? `Allowed once at ${at}` : 'Allowed once',
      rejected: at ? `Rejected at ${at}` : 'Rejected',
      expired: 'Expired without an answer',
      answeredElsewhere: 'Already answered elsewhere',
    })[status],
  connected: (n) => `Connected to ${countEn(n, 'source', 'sources')}`,
  sourceStatus: (status, names) =>
    ({
      connected: '',
      connecting: `Connecting to ${names}`,
      reconnecting: `Reconnecting to ${names}`,
      offline: `Offline: ${names}`,
      needsReauth: `Sign in to ${names} again`,
    })[status],
  doneWho: (name) => `Done: ${name}`,
  snoozedWho: (name, when) => `Snoozed until ${when}: ${name}`,
  sendState: (s, name) =>
    ({
      queued: `Queued for ${name}`,
      sending: `Sending to ${name}`,
      sent: `Sent to ${name}`,
      unconfirmed: `Checking whether it reached ${name}`,
      failed: `Not sent to ${name}`,
    })[s],
  failed: 'Sielio Inbox could not do that. Try again.',
  unreadable: 'Sielio Inbox could not read your inbox.',
  unreadableHint: 'Your messages are still in each source.',
  notUpdated: 'Could not update the inbox.',
  allowed: (agent) => `Allowed once: ${agent} keeps working`,
  rejected: (agent) => `Rejected: ${agent} did not run the command`,
  deferred: (n, when) => `${cap(countEn(n, 'conversation', 'conversations'))} moved to ${when}.`,
  undo: 'Undo',
  allClear: 'All clear.',
  nothingNeedsYou: 'Nothing needs you right now.',
  closeTitle: 'End of the day',
  canWait: (n, when) => `${cap(countEn(n, 'conversation', 'conversations'))} can wait until ${when}.`,
  approvalsStay: (agents) => `${joinEn(agents)}'s permission stays in view: it expires sooner.`,
  moveTo: (day) => `Move to ${day}`,
  reviewNow: 'Review now',
  leftFor: (everything, day) => `${everything ? 'Everything waits' : 'The rest waits'} until ${day}.`,
  goodbye: (weekend) => (weekend ? 'Have a good weekend.' : 'See you tomorrow.'),
  restUntil: (when) => `Sielio Inbox is resting until ${when}.`,
  restQuiet: 'Until then, it will not alert you.',
  forLater: (day, people, agents) => `For ${day}: ${whoEn(people, agents)}.`,
  peek: 'Look anyway',
  noAlertsUntil: (when) => `No alerts until ${when}`,
  restingUntil: (day) => `Resting until ${day}`,
  backToRest: 'Back to rest',
  openWindow: 'Open the window',
  you: 'You',
  youPrefix: 'You: ',
  working: 'Working',
  stillWorking: 'An agent is working on its turn. Its lamp lights when it ends.',
  sessionOver: 'The session ended or was stopped.',
  openApp: (app) => `Open ${app}`,
  openedApp: (app) => `${app} is open. Look for the session by its name there.`,
  noApp: (app) => `${app} was not found on this computer.`,
  answerInApp: (app) => `You only read the session here. Answer in ${app}.`,
  resumeHere: 'Resume here',
  answerThere: 'You only read the session here. Answer where it is open.',
  readOnly: 'Read only. Changes stay in Inbox.',
  toApp: (app) => `${app} hands it to the agent and tells it that it came through a tool.`,
  toSession: 'The session goes on in the background, in its own folder.',
  toThread: (author, channel) => `It is posted in ${channel}, in the thread of the last message by ${author}.`,
  trouble: {
    machine: 'That computer does not answer.',
    t3: 'T3 Code did not take it. Check that it is open.',
    moved: 'The thread went on with another session in T3 Code. Answer there.',
    open: 'The session is open somewhere else. Answer there.',
    asks: 'The agent waits for a choice or a permission. Resume the session to answer.',
    command: 'Claude Code takes what starts with / or ! as a command. Type it in its terminal.',
    folder: 'The folder of the session is gone.',
    untrusted: 'Claude Code does not trust that folder yet. Open it once in the terminal.',
    program: 'The agent did not take it.',
    gone: 'What you were answering is gone.',
    denied: 'Your account cannot write there.',
    auth: 'The account needs you to sign in again.',
    invalid: 'The server did not accept it.',
    limit: 'The server asked to wait. It leaves in a moment.',
    network: 'No connection. It leaves when it is back.',
  },
  outbox: (s) => ({ queued: 'Queued', sending: 'Sending', sent: 'Sent', unconfirmed: 'Unconfirmed', failed: 'Not sent' })[s],
  retry: 'Retry',
  unconfirmedHint: 'Sielio Inbox checks the source for it before offering to send again.',
  unsureHint: 'We do not know whether the agent got it. Check the session before you retry.',
  reason: (r) =>
    ({
      directMessage: 'A direct message you have not answered.',
      mention: 'You were mentioned in a channel.',
      threadYouFollow: 'A reply in a thread you are part of.',
      mailToYou: 'Written to you by someone you have written to before.',
      approvalPending: 'An agent is waiting for your permission.',
      agentWaiting: 'An agent finished its turn and is waiting for you.',
      newsletter: 'It is a newsletter.',
      channelNoMention: 'It is a channel where you were not mentioned.',
      group: 'It is a group.',
      newPerson: 'Someone new wrote only to you.',
      rule: 'One of your rules put it here.',
    })[r],
  whyHere: (text) => `Why it is here: ${text}`,
  source: (s) =>
    ({
      mattermost: 'Mattermost',
      mail: 'Mail',
      whatsapp: 'WhatsApp',
      agent: 'Agents',
      model: 'Models',
      telegram: 'Telegram',
      slack: 'Slack',
      googleChat: 'Google Chat',
      teams: 'Teams',
      other: 'Other',
    })[s],
  searchPlaceholder: 'Search everything, with or without accents',
  searchLabel: 'Search everything',
  inbox: 'Inbox',
  held: 'Snoozed',
  doneFilter: 'Done',
  filtersLabel: 'Filters',
  listLabel: 'Conversations',
  sources: 'Sources',
  noMatch: 'Nothing matches that search.',
  nothingHere: 'Nothing pending here.',
  noneSelected: 'No conversation selected.',
  snoozedUntil: (when) => `Snoozed until ${when}`,
  doneLabel: 'Done',
  bringNow: 'Bring back now',
  reopen: 'Reopen',
  ago: { now: 'now', min: (n) => `${n} min`, h: (n) => `${n} h`, yesterday: 'yesterday', d: (n) => `${n} d` },
  day: { today: 'today', tomorrow: 'tomorrow', on: (weekday) => weekday, date: (d) => d },
  at: (day, time) => `${day} at ${time}`,
};

export const STRINGS: Record<Lang, Strings> = { es, en };

/** The language of the views: the system's when the app tells us, otherwise the browser's. */
export function detectLang(preferred?: string | null): Lang {
  const tag = (preferred || (typeof navigator !== 'undefined' ? navigator.language : '') || 'en').toLowerCase();
  return tag.startsWith('es') ? 'es' : 'en';
}
