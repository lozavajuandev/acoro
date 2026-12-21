// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useApp } from '../lib/app';
import type { Api, Provider, SourceRequest } from '../lib/api';

const providers: Record<Provider, string> = {
  openai: 'OpenAI',
  claude: 'Claude',
  slack: 'Slack',
  gmail: 'Gmail',
  googlechat: 'Google Chat',
  teams: 'Teams',
};
const keys = Object.keys(providers) as Provider[];

interface Props {
  manage: NonNullable<Api['manageSource']>;
  accounts: string[];
  selected: string;
  onClose: () => void;
  onFinish: (account: string | null) => void;
}

export function Connections({ manage, accounts, selected, onClose, onFinish }: Props) {
  const { lang } = useApp();
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const ref = useRef<HTMLDialogElement>(null);
  const [provider, select] = useState<Provider>(() => keys.find((key) => 'live-' + key === selected) ?? 'openai');
  const [busy, setBusy] = useState(false);
  const [oauth, setOAuth] = useState(false);
  const [manual, setManual] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState('');
  const id = 'live-' + provider;
  const active = accounts.includes(id);
  const model = provider === 'openai' || provider === 'claude';
  const gmail = provider === 'gmail';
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
      <div className="providers" role="group" aria-label={tr('Fuentes', 'Sources')}>
        {keys.map((key) => (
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
              }
            }}
          >
            {providers[key]}
            {accounts.includes('live-' + key) && <span aria-label={tr('Conectado', 'Connected')}> ✓</span>}
          </button>
        ))}
      </div>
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
        {active ? (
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
              {!model && (
                <button
                  type="button"
                  className="btn p"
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
        ) : (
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
                      : tr('ID de la conversación', 'Conversation ID')}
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
            {(gmail || provider === 'slack') && (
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
                    : tr('Usar token de Slack', 'Use a Slack token')}
              </button>
            )}
          </>
        )}
      </section>
      {busy && (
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
  const company = google ? 'Google' : provider === 'teams' ? 'Microsoft' : 'Slack';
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
    const secret = field('desktopSecret');
    const value = secret?.value.trim();
    if (secret) secret.value = '';
    submit({
      provider,
      action: 'oauth',
      clientId: field('clientId')?.value.trim() || registered || '',
      ...(provider === 'slack' ? { target: field('channel')?.value.trim() } : {}),
      ...(value ? { secret: value } : {}),
    });
  }
  return (
    <form autoComplete="off" onSubmit={start}>
      {provider === 'slack' && (
        <label>
          {tr('ID de la conversación', 'Conversation ID')}
          <input
            name="channel"
            required
            disabled={busy}
            autoCapitalize="none"
            spellCheck={false}
            pattern="[CDG][A-Z0-9]{6,}"
            maxLength={254}
          />
        </label>
      )}
      <details open={!registered}>
        <summary>
          {tr('Configuración de OAuth', 'OAuth settings')} · {company}
        </summary>
        {!registered && (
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
            required={!registered}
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
              : 'Slack PKCE · http://localhost:49371/callback'}
        </p>
      </details>
      <button className="btn p" type="submit" disabled={busy || reading} data-key="↵">
        {tr('Continuar con', 'Continue with')} {company}
      </button>
    </form>
  );
}
