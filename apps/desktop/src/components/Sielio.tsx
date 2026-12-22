// SPDX-License-Identifier: GPL-3.0-or-later
// The account of the Sielio suite: optional, apart from the sources, and only a name and an email.
import { useEffect, useEffectEvent, useRef, useState } from 'react';
import type { Person, SielioAction } from '../lib/api';
import { useApp } from '../lib/app';

/** The initial of who is in, or a person when nobody is. */
export function Face({ person }: { person: Person | null }) {
  const initial = person && [...person.name][0]?.toUpperCase();
  return (
    <span className="face" aria-hidden="true">
      {initial || (
        <svg width={12} height={12} viewBox="0 0 16 16">
          <circle cx="8" cy="5" r="2.8" />
          <path d="M2.8 13.5c.6-2.7 2.6-4 5.2-4s4.6 1.3 5.2 4" />
        </svg>
      )}
    </span>
  );
}

interface Props {
  act: (action: SielioAction) => Promise<Person | null>;
  person: Person | null;
  onPerson: (person: Person | null) => void;
  onClose: () => void;
}

export function Sielio({ act, person, onPerson, onClose }: Props) {
  const { lang } = useApp();
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const ref = useRef<HTMLDialogElement>(null);
  /** The browser has the next step. */
  const [waiting, setWaiting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const errors: Record<string, string> = {
    closed: tr(
      'La sesión se cerró desde tu cuenta de Sielio. Vuelve a entrar cuando quieras.',
      'This session was closed from your Sielio account. Sign in again whenever you like.',
    ),
    network: tr(
      'Sin conexión con tu cuenta de Sielio. Todo lo demás sigue funcionando.',
      'Could not reach your Sielio account. Everything else keeps working.',
    ),
    timeout: tr('Se agotó el tiempo. Inténtalo otra vez.', 'Time ran out. Please try again.'),
    browser: tr('No pudimos abrir el navegador.', 'Could not open your browser.'),
    vault: tr('Desbloquea el llavero del sistema e inténtalo de nuevo.', 'Unlock the system keyring and try again.'),
  };
  const fail = (e: unknown) =>
    setError(errors[String(e)] ?? tr('No se completó. Inténtalo otra vez.', 'It was not completed. Please try again.'));

  useEffect(() => {
    const dialog = ref.current!;
    if (dialog.showModal) dialog.showModal();
    else dialog.setAttribute('open', '');
    return () => dialog.close?.();
  }, []);
  // The name may have changed on the web, or the session may be closed there.
  const check = useEffectEvent(() =>
    act('check').then(onPerson, (e) => {
      if (e !== 'closed') return;
      onPerson(null);
      fail(e);
    }),
  );
  useEffect(() => void check(), []);

  const attempt = useRef(0);
  async function enter() {
    const mine = ++attempt.current;
    setWaiting(true);
    setError('');
    try {
      onPerson(await act('enter'));
    } catch (e) {
      // A newer attempt took its place, or the person cancelled.
      if (mine !== attempt.current) return;
      if (e !== 'cancelled') fail(e);
    }
    if (mine === attempt.current) setWaiting(false);
  }
  async function leave() {
    setBusy(true);
    setError('');
    try {
      onPerson(await act('leave'));
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  }
  const title = tr('Cuenta de Sielio', 'Sielio account');
  return (
    <dialog
      ref={ref}
      className="connections"
      aria-label={title}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <header>
        <h2>{title}</h2>
        <button className="btn" type="button" data-key="Esc" onClick={onClose}>
          {tr('Cerrar', 'Close')}
        </button>
      </header>
      {person ? (
        <>
          <div className="whoami">
            <Face person={person} />
            <div>
              <b>{person.name}</b>
              <span>{person.email}</span>
            </div>
          </div>
          <div className="acts">
            <button
              type="button"
              className="btn"
              title={tr('Nombre, apps conectadas y eliminar la cuenta', 'Name, connected apps and deleting the account')}
              onClick={() => void act('manage').catch(fail)}
            >
              {tr('Gestionar', 'Manage')}
            </button>
            <button type="button" className="btn" disabled={busy} onClick={() => void leave()}>
              {tr('Salir', 'Sign out')}
            </button>
          </div>
        </>
      ) : (
        <>
          <p>
            {tr(
              'Una sola cuenta para Calendar, Focus e Inbox. Es opcional: Sielio recibe tu nombre y tu correo, nunca tus mensajes.',
              'One account for Calendar, Focus and Inbox. It is optional: Sielio receives your name and email, never your messages.',
            )}
          </p>
          <div className="acts">
            <button type="button" className={waiting ? 'btn' : 'btn p'} onClick={() => void enter()}>
              {waiting ? tr('Abrir otra vez', 'Open again') : tr('Crear cuenta o entrar', 'Create account or sign in')}
            </button>
            {waiting && (
              <button type="button" className="btn" onClick={() => void act('cancel').catch(fail)}>
                {tr('Cancelar', 'Cancel')}
              </button>
            )}
            <span className="meta" role="status">
              {waiting
                ? tr('Termina en el navegador.', 'Finish in your browser.')
                : tr('Por ahora, con tu cuenta de Google.', 'For now, with your Google account.')}
            </span>
          </div>
        </>
      )}
      {error && <p role="alert">{error}</p>}
    </dialog>
  );
}
