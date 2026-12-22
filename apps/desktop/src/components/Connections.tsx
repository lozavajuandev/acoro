// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useApp } from '../lib/app';
import type { Api, Provider, SourceRequest } from '../lib/api';

const providers: Record<Provider, string> = {
  openai: 'OpenAI',
  claude: 'Claude',
  slack: 'Slack',
  mattermost: 'Mattermost',
  gmail: 'Gmail',
  googlechat: 'Google Chat',
  teams: 'Teams',
  agents: 'Claude Code · Codex',
};
const keys = Object.keys(providers) as Provider[];

interface Props {
  manage: NonNullable<Api['manageSource']>;
  accounts: string[];
  /** Accounts whose access ended. They can sign in again without losing their history. */
  expired?: string[];
  selected: string;
  onClose: () => void;
  onAgents?: () => void;
  onFinish: (account: string | null) => void;
}

export function Connections({ manage, accounts, expired = [], selected, onClose, onFinish, onAgents }: Props) {
  const { lang, api } = useApp();
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const ref = useRef<HTMLDialogElement>(null);
  const [provider, select] = useState<Provider>(
    () => keys.find((key) => 'live-' + key === selected) ?? (onAgents ? 'mattermost' : 'openai'),
  );
  const [rooms, setRooms] = useState<[string, string][]>([]);
  useEffect(() => api.onRooms?.(setRooms), [api]);
  const [busy, setBusy] = useState(false);
  const [oauth, setOAuth] = useState(false);
  const [manual, setManual] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState('');
  const id = 'live-' + provider;
  const active = accounts.includes(id);
  const [again, signAgain] = useState(false);
  const renewable = expired.includes(id) && ['mattermost', 'slack', 'gmail'].includes(provider);
  const model = provider === 'openai' || provider === 'claude';
  const gmail = provider === 'gmail';
  const mm = provider === 'mattermost';
  const agents = provider === 'agents';
  const [advanced, toggleAdvanced] = useState(
    !onAgents || model || accounts.some((id) => id === 'live-claude' || id === 'live-openai'),
  );
  const name = providers[provider];
  const title = tr('Conexiones', 'Connections');
  const errors = new Map([
    [
      'grant',
      tr(
        'El proveedor rechazó el acceso. Revisa el registro OAuth o vuelve a autorizar la cuenta.',
        'Access denied. Check the OAuth registration or authorize the account again.',
      ),
    ],
    [
      'registration',
      tr(
        'El servidor no aceptó el registro automático. Usa el ID de una app pública de Mattermost en Opciones avanzadas o un token personal.',
        'The server declined automatic registration. Use a public Mattermost client ID in Advanced settings or a personal token.',
      ),
    ],
    ['server', tr('Usa la dirección HTTPS de tu servidor.', 'Use the HTTPS address of your server.')],
    [
      'machine',
      tr(
        'Un equipo no respondió. Comprueba que esté encendido y que puedas entrar con ssh sin escribir una contraseña.',
        'A computer did not answer. Check that it is on and that ssh gets in without typing a password.',
      ),
    ],
    [
      'machine_name',
      tr(
        'Escribe hasta cuatro nombres de SSH separados por comas, sin opciones ni direcciones web.',
        'Enter up to four SSH names separated by commas, without options or web addresses.',
      ),
    ],
    ['setup', tr('Revisa el ID del cliente de escritorio.', 'Check the desktop client ID.')],
    [
      'vault',
      tr('Desbloquea el llavero del sistema e inténtalo de nuevo.', 'Unlock the system keyring and try again.'),
    ],
    [
      'missing',
      tr(
        'Falta la credencial en el llavero. Desconecta la fuente para volver a añadirla.',
        'Missing credential. Disconnect this source to add it again.',
      ),
    ],
    ['browser', tr('No pudimos abrir el navegador.', 'Could not open your browser.')],
    ['port', tr('El puerto local está ocupado. Intenta de nuevo.', 'Local port unavailable. Try again.')],
    ['cancelled', tr('Acceso cancelado.', 'Sign-in cancelled.')],
    ['timeout', tr('Se agotó el tiempo. Vuelve a iniciar sesión.', 'Sign-in timed out. Try again.')],
    ['busy', tr('Ya hay una autorización en curso.', 'Another sign-in is in progress.')],
    ['auth', tr('Revisa la credencial y los permisos de la cuenta.', 'Check your credential and account permissions.')],
    ['denied', tr('La cuenta no tiene permiso para leer esta fuente.', 'This account may not read this source.')],
    [
      'other_account',
      tr(
        'Esa es otra cuenta. Entra con la misma o desconecta esta fuente antes de cambiarla.',
        'That is a different account. Use the same one, or disconnect this source before changing it.',
      ),
    ],
    ['invalid', tr('Revisa los datos y el acceso al recurso.', 'Check the details and your access to the resource.')],
    [
      'network',
      tr('No se pudo contactar con el servicio. Intenta de nuevo.', 'Could not reach the service. Try again.'),
    ],
    ['format', tr('No pudimos leer la respuesta del servicio.', 'Could not read the service response.')],
    [
      'channel',
      tr(
        'Verifica el ID, el permiso de historial y el acceso al canal.',
        'Check the ID, history scope and channel access.',
      ),
    ],
    ['limit', tr('Se alcanzó el límite del servicio. Intenta más tarde.', 'Service limit reached. Try again later.')],
  ]);
  useEffect(() => {
    const dialog = ref.current!;
    if (dialog.showModal) dialog.showModal();
    else dialog.setAttribute('open', '');
    return () => dialog.close?.();
  }, []);

  async function run(input: SourceRequest) {
    setOAuth(input.action === 'oauth');
    setBusy(true);
    setError('');
    try {
      await manage(input);
      onFinish(input.action === 'disconnect' ? null : id);
    } catch (e) {
      setError(errors.get(String(e)) ?? tr('No se pudo completar la operación.', 'Could not complete this action.'));
      setRooms([]);
      setBusy(false);
      setOAuth(false);
    }
  }
  function connect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = event.currentTarget;
    const secret = form.elements.namedItem('secret') as HTMLInputElement;
    const target = form.elements.namedItem('target') as HTMLInputElement;
    const value = secret.value.trim();
    secret.value = '';
    void run({ action: 'connect', provider, target: target.value.trim(), secret: value });
  }
  return (
    <dialog
      ref={ref}
      className="connections"
      aria-label={title}
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) onClose();
      }}
    >
      <header>
        <h2>{title}</h2>
        <button className="btn" type="button" data-key="Esc" disabled={busy} onClick={onClose}>
          {tr('Cerrar', 'Close')}
        </button>
      </header>
      <p>
        {tr(
          'Los mensajes se guardan cifrados en este equipo y las credenciales en el llavero del sistema.',
          'Messages are encrypted on this device. Credentials stay in the system keyring.',
        )}
      </p>
      {onAgents && (
        <button type="button" className="agentjump" disabled={busy} onClick={onAgents}>
          <b>{tr('Hilos de agentes', 'Agent threads')}</b>
          <span>{tr('Abrir hilos', 'Open threads')} →</span>
        </button>
      )}
      <div className="providers" role="group" aria-label={tr('Fuentes', 'Sources')}>
        {keys
          .filter((key) => advanced || !['openai', 'claude'].includes(key))
          .map((key) => (
            <button
              key={key}
              type="button"
              aria-pressed={provider === key}
              disabled={busy}
              onClick={() => {
                if (provider !== key) {
                  select(key);
                  setManual(false);
                  setError('');
                  setConfirm(false);
                  signAgain(false);
                }
              }}
            >
              {providers[key]}
              {onAgents && ['openai', 'claude'].includes(key) ? ' API' : ''}
              {accounts.includes('live-' + key) && <span aria-label={tr('Conectado', 'Connected')}> ✓</span>}
            </button>
          ))}
      </div>
      {onAgents && !advanced && (
        <button type="button" className="link more-api" disabled={busy} onClick={() => toggleAdvanced(true)}>
          {tr('Mostrar opciones de API', 'Show API options')}
        </button>
      )}
      <section key={provider} aria-busy={busy}>
        <h3>{provider === 'openai' ? tr('ChatGPT vía API de OpenAI', 'ChatGPT via OpenAI API') : name}</h3>
        <p>
          {model
            ? tr(
                'Los mensajes de este chat se envían al proveedor. La API se factura por separado y no importa tu historial web.',
                'Messages in this chat go to the provider. API usage is billed separately and does not import your web history.',
              )
            : gmail
              ? tr(
                  'Lee los últimos 15 correos sin marcarlos como leídos. IMAP requiere permiso completo de Gmail. Inbox solo consulta la bandeja de entrada.',
                  'Read the latest 15 emails without marking them read. IMAP requires full Gmail access. Inbox only reads your inbox.',
                )
              : mm
                ? tr(
                    'Trae los mensajes nuevos cada 10 segundos. Al conectar lee tus 8 canales más recientes. Si no indicas un ID, Inbox pedirá a tu servidor registrar un cliente público.',
                    'Brings new messages every 10 seconds. Connecting reads your 8 most recent channels. Unless you provide an ID, Inbox asks your server to register a public client.',
                  )
                : agents
                  ? tr(
                      'Lee tus sesiones de los últimos siete días en este equipo y las actualiza cada 20 segundos. No inicia sesión, no usa tu cupo y no escribe en ellas.',
                      'Reads your sessions of the last seven days on this computer and updates them every 20 seconds. It does not sign in, use your quota or write in them.',
                    )
                : provider === 'slack'
                  ? tr(
                      'Lee los últimos 15 mensajes de una conversación de Slack.',
                      'Read the last 15 messages in one Slack conversation.',
                    )
                  : tr(
                      'Solo lectura. Hasta 15 mensajes por conversación en los primeros 8 chats o espacios.',
                      'Read only. Up to 15 messages per conversation in the first 8 chats or spaces.',
                    )}
          {provider === 'teams' && tr(' Usa tu cuenta de trabajo o educativa.', ' Use your work or school account.')}
        </p>
        {agents && !confirm && <Computers active={active} busy={busy} submit={run} />}
        {active && !again ? (
          confirm ? (
            <>
              <p>
                {tr(
                  'Al desconectar se quitarán de Inbox los mensajes de esta fuente.',
                  'Disconnecting will remove this source’s messages from Inbox.',
                )}
              </p>
              <div className="acts">
                <button
                  type="button"
                  className="btn p"
                  disabled={busy}
                  onClick={() => void run({ action: 'disconnect', provider })}
                >
                  {tr('Confirmar desconexión', 'Confirm disconnect')}
                </button>
                <button type="button" className="btn" disabled={busy} onClick={() => setConfirm(false)}>
                  {tr('Cancelar', 'Cancel')}
                </button>
              </div>
            </>
          ) : (
            <div className="acts">
              {renewable && (
                <button type="button" className="btn p" disabled={busy} onClick={() => signAgain(true)}>
                  {tr('Volver a autorizar', 'Sign in again')}
                </button>
              )}
              {!model && (
                <button
                  type="button"
                  className={renewable || agents ? 'btn' : 'btn p'}
                  disabled={busy}
                  onClick={() => void run({ action: 'refresh', provider })}
                >
                  {tr('Actualizar', 'Refresh')}
                </button>
              )}
              <button type="button" className="btn" disabled={busy} onClick={() => setConfirm(true)}>
                {tr('Desconectar', 'Disconnect')}
              </button>
            </div>
          )
        ) : agents ? null : (
          <>
            {!model && !manual ? (
              <SignIn provider={provider} busy={busy} submit={run} />
            ) : (
              <form autoComplete="off" onSubmit={connect}>
                <label>
                  {model
                    ? tr('ID del modelo', 'Model ID')
                    : gmail
                      ? tr('Correo de Google', 'Google email')
                      : mm
                        ? tr('Servidor de Mattermost', 'Mattermost server')
                        : tr('Enlace de la conversación o ID', 'Conversation link or ID')}
                  <input
                    name="target"
                    required
                    type={gmail ? 'email' : 'text'}
                    disabled={busy}
                    spellCheck={false}
                    autoCapitalize="none"
                    maxLength={254}
                  />
                </label>
                <label>
                  {model
                    ? tr('Clave de API', 'API key')
                    : gmail
                      ? tr('Contraseña de aplicación', 'App password')
                      : mm
                        ? tr('Token personal', 'Personal token')
                        : tr('Token de Slack', 'Slack token')}
                  <input
                    name="secret"
                    required
                    type="password"
                    autoComplete="new-password"
                    disabled={busy}
                    maxLength={4096}
                  />
                </label>
                <button className="btn p" type="submit" disabled={busy} data-key="↵">
                  {tr('Conectar', 'Connect')} {name}
                </button>
              </form>
            )}
            {(gmail || mm || provider === 'slack') && (
              <button
                type="button"
                className="link manual"
                disabled={busy}
                onClick={() => {
                  setManual(!manual);
                  setError('');
                }}
              >
                {manual
                  ? tr('Volver a OAuth', 'Back to OAuth')
                  : gmail
                    ? tr('Usar contraseña de aplicación', 'Use an app password')
                    : mm
                      ? tr('Usar token personal', 'Use personal token')
                      : tr('Usar token de Slack', 'Use a Slack token')}
              </button>
            )}
          </>
        )}
      </section>
      {busy && rooms.length > 0 && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            const target = (e.currentTarget.elements.namedItem('room') as HTMLSelectElement).value;
            setRooms([]);
            void manage({ action: 'select', provider: 'slack', target }).catch(() =>
              setError(tr('Vuelve a conectar Slack.', 'Reconnect Slack.')),
            );
          }}
        >
          <label>
            {tr('Elige un canal', 'Choose a channel')}
            <select name="room">
              {rooms.map(([id, title]) => (
                <option value={id} key={id}>
                  #{title}
                </option>
              ))}
            </select>
          </label>
          <button className="btn p" type="submit">
            {tr('Añadir canal', 'Add channel')}
          </button>
        </form>
      )}
      {busy && !rooms.length && (
        <p role="status">
          {oauth
            ? tr('Completa el acceso en el navegador.', 'Finish signing in through your browser.')
            : tr('Un momento…', 'Working…')}
        </p>
      )}
      {busy && oauth && (
        <button
          type="button"
          className="link manual"
          onClick={() => void manage({ provider, action: 'cancel' }).catch(() => {})}
        >
          {tr('Cancelar acceso', 'Cancel sign-in')}
        </button>
      )}
      {error && <p role="alert">{error}</p>}
    </dialog>
  );
}

/** The computers whose agents are read. This one is always there and needs nothing. */
function Computers({
  active,
  busy,
  submit,
}: {
  active: boolean;
  busy: boolean;
  submit: (input: SourceRequest) => void;
}) {
  const { api, lang } = useApp();
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [saved, setSaved] = useState('');
  useEffect(() => {
    let live = true;
    api
      .oauthClients?.()
      .then((known) => live && setSaved(known.agents ?? ''))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [api]);
  function start(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const names = event.currentTarget.elements.namedItem('machines') as HTMLInputElement;
    submit({ action: 'connect', provider: 'agents', target: names.value.trim(), secret: '' });
  }
  return (
    <form autoComplete="off" onSubmit={start}>
      <label>
        {tr('Otros equipos, por su nombre de SSH (opcional)', 'Other computers, by their SSH name (optional)')}
        <input
          key={saved}
          name="machines"
          defaultValue={saved}
          placeholder="studio, oficina"
          disabled={busy}
          spellCheck={false}
          autoCapitalize="none"
          maxLength={254}
        />
      </label>
      <p>
        {tr(
          'Usa el nombre que escribes después de ssh. Inbox entra con tu llave y no guarda contraseñas.',
          'Use the name you type after ssh. Inbox gets in with your key and keeps no password.',
        )}
      </p>
      <button className="btn p" type="submit" disabled={busy} data-key="↵">
        {active ? tr('Guardar equipos', 'Save computers') : tr('Ver mis sesiones', 'See my sessions')}
      </button>
    </form>
  );
}

function SignIn({
  provider,
  busy,
  submit,
}: {
  provider: Provider;
  busy: boolean;
  submit: (input: SourceRequest) => void;
}) {
  const { api, lang } = useApp();
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [clients, setClients] = useState<Partial<Record<Provider, string | null>>>({});
  const google = provider === 'gmail' || provider === 'googlechat';
  const mm = provider === 'mattermost';
  const slack = provider === 'slack';
  const company = google ? 'Google' : provider === 'teams' ? 'Microsoft' : mm ? 'Mattermost' : 'Slack';
  useEffect(() => {
    let live = true;
    api
      .oauthClients?.()
      .then((ids) => {
        if (live) setClients(ids);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [api]);
  const registered = clients[provider];
  const [badFile, setBadFile] = useState(false);
  const [reading, setReading] = useState(false);
  // Only read Google's public desktop registration. Ignore all endpoints in the file.
  async function importGoogle(input: HTMLInputElement) {
    const file = input.files?.[0];
    const form = input.form;
    if (!file || !form) return;
    input.value = '';
    setReading(true);
    const id = form.elements.namedItem('clientId') as HTMLInputElement;
    const secret = form.elements.namedItem('desktopSecret') as HTMLInputElement;
    secret.value = '';
    try {
      if (file.size > 32768) throw new Error();
      const data = JSON.parse(await file.text())?.installed;
      if (
        typeof data?.client_id !== 'string' ||
        !data.client_id.endsWith('.apps.googleusercontent.com') ||
        data.client_id.length > 256 ||
        (data.client_secret !== undefined && typeof data.client_secret !== 'string')
      )
        throw new Error();
      id.value = data.client_id;
      secret.value = data.client_secret ?? '';
      setBadFile(false);
    } catch {
      setBadFile(true);
    } finally {
      setReading(false);
    }
  }
  function start(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = event.currentTarget;
    const field = (key: string) => form.elements.namedItem(key) as HTMLInputElement | null;
    if (slack && !registered && !field('clientId')?.value.trim()) {
      form.querySelector('details')!.open = true;
      field('clientId')?.focus();
      return;
    }
    const secret = field('desktopSecret');
    const value = secret?.value.trim();
    if (secret) secret.value = '';
    submit({
      provider,
      action: 'oauth',
      clientId: field('clientId')?.value.trim() || registered || '',
      ...(slack || mm ? { target: field('channel')?.value.trim() } : {}),
      ...(value ? { secret: value } : {}),
    });
  }
  return (
    <form autoComplete="off" onSubmit={start}>
      {mm && (
        <label>
          {tr('Servidor de Mattermost', 'Mattermost server')}
          <input
            name="channel"
            type="url"
            required
            placeholder="https://chat.example.org"
            disabled={busy}
            spellCheck={false}
            autoCapitalize="none"
            maxLength={254}
          />
        </label>
      )}
      {slack && !registered && (
        <p>
          {tr(
            'Falta registrar Sielio en Slack. Si ya tienes un ID de cliente, introdúcelo en Opciones avanzadas.',
            'Sielio needs a Slack registration. If you have a client ID, enter it in Advanced settings.',
          )}
        </p>
      )}
      <details open={!registered && !mm && !slack}>
        <summary>
          {tr('Opciones avanzadas', 'Advanced settings')} · {company}
        </summary>
        {slack && (
          <label>
            {tr('Enlace de conversación o ID opcional', 'Optional conversation link or ID')}
            <input name="channel" disabled={busy} autoCapitalize="none" spellCheck={false} maxLength={1024} />
          </label>
        )}
        {!registered && !mm && !slack && (
          <p>
            {tr(
              'Esta compilación necesita el ID de una aplicación de escritorio.',
              'This build needs a desktop application ID.',
            )}
          </p>
        )}
        {google && (
          <label className="registration">
            {tr('Importar JSON de Google Cloud', 'Import Google Cloud JSON')}
            <input
              type="file"
              accept=".json,application/json"
              disabled={busy || reading}
              onChange={(event) => void importGoogle(event.currentTarget)}
            />
          </label>
        )}
        {badFile && (
          <p role="alert">
            {tr('Elige el JSON de un cliente de escritorio de Google.', 'Choose a Google desktop client JSON file.')}
          </p>
        )}
        <label>
          {tr('ID de cliente', 'Client ID')}
          <input
            key={registered || 'custom'}
            name="clientId"
            required={!registered && !mm && !slack}
            defaultValue={registered || ''}
            disabled={busy}
            spellCheck={false}
            autoCapitalize="none"
            maxLength={256}
          />
        </label>
        {google && (
          <label>
            {tr('Secreto del cliente de escritorio, si se requiere', 'Desktop client secret, if required')}
            <input type="password" name="desktopSecret" autoComplete="new-password" disabled={busy} maxLength={512} />
          </label>
        )}
        <p>
          {google
            ? tr('Google Cloud · Cliente de tipo Escritorio', 'Google Cloud · Desktop app client')
            : provider === 'teams'
              ? 'Microsoft Entra · http://localhost'
              : mm
                ? 'Mattermost · http://127.0.0.1:49372/callback'
                : 'Slack PKCE · http://localhost:49371/callback'}
        </p>
      </details>
      <button className="btn p" type="submit" disabled={busy || reading} data-key="↵">
        {tr('Continuar con', 'Continue with')} {company}
      </button>
    </form>
  );
}
