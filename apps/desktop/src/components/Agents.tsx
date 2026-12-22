// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useImperativeHandle, useRef, useState, type Ref } from 'react';
import { useApp } from '../lib/app';
import type { Agent, Clients } from '../lib/api';
import type { ConversationRow } from '../lib/types';
import { Icon } from './Icons';
import { Row } from './Row';
import '@xterm/xterm/css/xterm.css';

type Tab = { key: number; agent: Agent; resume: boolean; folder: boolean; session?: ConversationRow };
const names = { codex: 'Codex', claude: 'Claude Code' };
const choices = ['codex', 'claude'] as const;
/** Terminals open at once, and sessions listed before asking for all of them. */
const MOST = 8;

export interface Desk {
  /** Go on with a session in a terminal of its own. */
  resume: (row: ConversationRow) => void;
}
interface Props {
  ref?: Ref<Desk>;
  visible: boolean;
  /** The sessions of Claude Code and Codex, or null while Inbox does not read them. */
  sessions: ConversationRow[] | null;
  /** A computer did not answer: its sessions may be old. */
  late: boolean;
  onConnect: () => void;
  /** Read a session in Inbox. */
  onRead: (id: string) => void;
}

export function Agents({ ref, visible, sessions, late, onConnect, onRead }: Props) {
  const { api, lang } = useApp();
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [clients, setClients] = useState<Clients>();
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [active, select] = useState(0);
  const [folder, setFolder] = useState(false);
  const [closing, confirm] = useState(0);
  const [all, showAll] = useState(false);
  const serial = useRef(0);
  useEffect(() => {
    if (visible)
      void api
        .agentClients?.()
        .then(setClients)
        .catch(() => setClients({ codex: false, claude: false, folders: false }));
  }, [visible, api]);
  function start(agent: Agent, resume: boolean, session?: ConversationRow) {
    const key = ++serial.current;
    setTabs((prev) => [...prev, { key, agent, resume, folder, session }]);
    select(key);
  }
  useImperativeHandle(ref, () => ({
    resume(row) {
      const here = tabs.find((tab) => tab.session?.id === row.id);
      if (here) select(here.key);
      else if (tabs.length < MOST) start(row.title === names.codex ? 'codex' : 'claude', true, row);
      else select(0);
    },
  }));
  function close(key: number) {
    setTabs((prev) => prev.filter((tab) => tab.key !== key));
    select(0);
    confirm(0);
  }
  return (
    <section className="agentdesk" hidden={!visible}>
      <div className="agentbar">
        <div className="agenttabs">
          <button
            type="button"
            aria-pressed={!active}
            onClick={() => {
              select(0);
              confirm(0);
            }}
          >
            + {tr('Hilo', 'Thread')}
          </button>
          {tabs.map((tab) => (
            <button
              key={tab.key}
              type="button"
              aria-pressed={active === tab.key}
              onClick={() => {
                select(tab.key);
                confirm(0);
              }}
            >
              {tab.session?.channel ?? `${names[tab.agent]} · ${tab.key}`}
            </button>
          ))}
        </div>
        {active > 0 &&
          (closing === active ? (
            <>
              <button type="button" className="link" onClick={() => confirm(0)}>
                {tr('Cancelar', 'Cancel')}
              </button>
              <button type="button" className="btn" onClick={() => close(active)}>
                {tr('Cerrar sesión de trabajo', 'End session')}
              </button>
            </>
          ) : (
            <button type="button" className="link" onClick={() => confirm(active)}>
              {tr('Cerrar hilo', 'Close thread')}
            </button>
          ))}
      </div>
      {!active && (
        <div className="agenthome">
          <h2>{tr('Hilos de agentes', 'Agent threads')}</h2>
          {!sessions ? (
            <div className="agentchoice">
              <Icon name="agent" size={22} />
              <p className="meta">
                {tr(
                  'Mira aquí tus sesiones de Claude Code y Codex, sin importar en qué app las abriste: cuáles te esperan y cuáles siguen trabajando.',
                  'See your Claude Code and Codex sessions here, whatever app you opened them in: which ones wait for you and which ones are working.',
                )}
              </p>
              <div className="acts">
                <button type="button" className="btn p" onClick={onConnect}>
                  {tr('Ver mis sesiones', 'See my sessions')}
                </button>
              </div>
            </div>
          ) : (
            <>
              {late && (
                <p className="meta" role="status">
                  {tr(
                    'Un equipo no responde. Sus sesiones pueden estar atrasadas.',
                    'A computer does not answer. Its sessions may be out of date.',
                  )}
                </p>
              )}
              {sessions.length ? (
                <ul className="agentthreads">
                  {(all ? sessions : sessions.slice(0, MOST)).map((row) => (
                    <li key={row.id}>
                      <Row row={row} onSelect={() => onRead(row.id)} />
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="meta">
                  {tr('No hay sesiones en los últimos siete días.', 'There are no sessions in the last seven days.')}
                </p>
              )}
              <div className="acts">
                {sessions.length > MOST && (
                  <button type="button" className="link" onClick={() => showAll(!all)}>
                    {all
                      ? tr('Ver menos', 'Show fewer')
                      : tr(`Ver las ${sessions.length} sesiones`, `See all ${sessions.length} sessions`)}
                  </button>
                )}
                <button type="button" className="link" onClick={onConnect}>
                  {tr('Elegir equipos', 'Choose computers')}
                </button>
              </div>
            </>
          )}
          <h3>{tr('Abrir en una terminal de Inbox', 'Open in an Inbox terminal')}</h3>
          <p className="meta">
            {tr(
              'Usa el programa oficial de Codex o Claude Code, con tu cuenta.',
              'It uses the official Codex or Claude Code program, with your account.',
            )}
          </p>
          {choices.map((agent) => (
            <div className="agentchoice" key={agent}>
              <Icon name="agent" size={22} />
              <div>
                <b>{names[agent]}</b>
                <p className="meta">
                  {!clients
                    ? tr('Comprobando…', 'Checking…')
                    : clients[agent]
                      ? agent === 'codex'
                        ? 'ChatGPT'
                        : 'Claude'
                      : tr('Cliente no instalado', 'Client not installed')}
                </p>
              </div>
              <div className="acts">
                <button
                  className="btn"
                  type="button"
                  disabled={!clients?.[agent] || tabs.length >= MOST}
                  onClick={() => start(agent, true)}
                >
                  {tr('Retomar', 'Resume')}
                </button>
                <button
                  className="btn p"
                  type="button"
                  disabled={!clients?.[agent] || tabs.length >= MOST}
                  onClick={() => start(agent, false)}
                >
                  {tr('Nuevo hilo', 'New thread')}
                </button>
              </div>
            </div>
          ))}
          {tabs.length >= MOST && (
            <p role="status">{tr('Cierra una pestaña antes de abrir otra.', 'Close a tab before opening another.')}</p>
          )}
          {clients?.folders && (
            <label>
              <input type="checkbox" checked={folder} onChange={(e) => setFolder(e.target.checked)} />
              {tr(' Elegir carpeta de proyecto al abrir un hilo', ' Choose a project folder when opening a thread')}
            </label>
          )}
          <p className="meta">
            {tr(
              'Carpeta predeterminada: ~/Sielio. Nunca se adjuntan mensajes de Inbox automáticamente.',
              'Default folder: ~/Sielio. Inbox messages are never attached automatically.',
            )}
          </p>
        </div>
      )}
      {tabs.map((tab) => (
        <ClientView key={tab.key} tab={tab} shown={visible && active === tab.key} />
      ))}
    </section>
  );
}

function ClientView({ tab, shown }: { tab: Tab; shown: boolean }) {
  const { lang } = useApp();
  const el = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState('starting');
  const activate = useRef<() => void>(() => {});
  useEffect(() => {
    const host = el.current!;
    let stopped = false;
    let dispose = () => {};
    async function run() {
      const [{ Terminal }, { FitAddon }, { invoke, Channel }] = await Promise.all([
        import('@xterm/xterm'),
        import('@xterm/addon-fit'),
        import('@tauri-apps/api/core'),
      ]);
      if (stopped) return;
      let id: number | undefined;
      let ended = false;
      const term = new Terminal({
        fontSize: 13,
        fontFamily: 'Menlo, monospace',
        scrollback: 2000,
        theme: { background: '#191b19', foreground: '#f2f1e9', cursor: '#ffffff' },
        cursorBlink: true,
        // Text from an agent can carry links with a different address behind. None opens from here.
        linkHandler: { activate: () => {} },
      });
      const fit = new FitAddon();
      term.loadAddon(fit);
      term.open(host);
      term.parser.registerOscHandler(52, () => true);
      const sync = () => {
        if (!stopped && host.clientWidth && host.clientHeight) {
          fit.fit();
          term.focus();
        }
      };
      activate.current = sync;
      const watch = new ResizeObserver(sync);
      watch.observe(host);
      sync();
      const stop = (session: number) => void invoke('agent_close', { id: session }).catch(() => {});
      dispose = () => {
        watch.disconnect();
        term.dispose();
        if (id !== undefined && !ended) stop(id);
      };
      const output = new Channel<number[] | null>((chunk) => {
        if (stopped) return;
        if (chunk === null) {
          ended = true;
          setStatus('ended');
        } else term.write(Uint8Array.from(chunk));
      });
      const { agent, resume, folder, session } = tab;
      id = await invoke<number>('agent_start', {
        request: { agent, resume, folder, conversation: session?.id ?? null, cols: term.cols, rows: term.rows },
        output,
      });
      if (stopped) {
        stop(id);
        return;
      }
      if (ended) return;
      setStatus('');
      let pending = Promise.resolve();
      term.onData((data) => {
        pending = pending
          .then(async () => {
            if (!stopped && !ended) await invoke('agent_input', { id, data });
          })
          .catch(() => {
            if (!stopped) setStatus('error');
          });
      });
      term.onResize(({ cols, rows }) => {
        if (!ended) void invoke('agent_resize', { id, cols, rows }).catch(() => {});
      });
      sync();
    }
    run().catch((err) => {
      if (!stopped) setStatus(err === 'cancelled' ? 'cancelled' : 'error');
    });
    return () => {
      stopped = true;
      dispose();
    };
  }, [tab]);
  useEffect(() => {
    if (shown) activate.current();
  }, [shown]);
  const es = lang === 'es';
  return (
    <div className="agentpane" hidden={!shown}>
      <div ref={el} className="agentterminal" />
      {status && (
        <div className="agentstatus" role="status">
          {status === 'starting'
            ? es
              ? 'Abriendo…'
              : 'Opening…'
            : status === 'ended'
              ? es
                ? 'El cliente terminó. Puedes retomar el hilo desde el selector.'
                : 'Client closed. Resume from the thread picker.'
              : status === 'cancelled'
                ? es
                  ? 'Selección cancelada.'
                  : 'Selection cancelled.'
                : es
                  ? 'No se pudo abrir la sesión. Revisa la instalación del cliente.'
                  : 'Could not open this session. Check the client installation.'}
        </div>
      )}
    </div>
  );
}
