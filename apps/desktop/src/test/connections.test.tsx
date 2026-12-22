// SPDX-License-Identifier: GPL-3.0-or-later
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, test, vi } from 'vitest';
import { AppProvider } from '../lib/app';
import { createMockApi } from '../lib/mock';
import type { Api, Provider, SourceRequest } from '../lib/api';
import { Window } from '../views/Window';
import { Panel } from '../views/Panel';

const clock = () => new Date(2026, 11, 18, 15, 24);
function session(provider?: Provider, canReply = false) {
  const base = createMockApi(clock);
  const accountId = 'live-' + provider;
  const manageSource = vi.fn(async (_req: SourceRequest) => {});
  const api: Api = {
    ...base,
    manageSource,
    openWindow: vi.fn(async () => {}),
    async snapshot() {
      const s = await base.snapshot();
      return {
        ...s,
        sources: provider ? [{ ...s.sources[0], accountId, canReply }] : [],
        groups: s.groups.map((g) => ({ ...g, rows: provider ? g.rows.map((r) => ({ ...r, accountId })) : [] })),
      };
    },
    async conversation(id) {
      const d = await base.conversation(id);
      return { ...d, row: { ...d.row, accountId } };
    },
  };
  return { api, manageSource, user: userEvent.setup() };
}

test('the browser demo has no credential prompt', async () => {
  render(
    <AppProvider api={createMockApi(clock)} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  await screen.findByRole('heading', { name: 'Diseño' });
  expect(screen.queryByText('Conexiones')).toBeNull();
  expect(document.querySelector('input[type="password"]')).toBeNull();
});

test('the panel routes onboarding to the full window', async () => {
  const { api, user, manageSource } = session();
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Panel />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Abrir Inbox' }));
  expect(api.openWindow).toHaveBeenCalledTimes(1);
  expect(manageSource).not.toHaveBeenCalled();
});

test('only submission sends a credential, which is cleared even on error', async () => {
  const { api, user, manageSource } = session();
  manageSource.mockRejectedValueOnce('fictional-private-value');
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Conectar fuente' }));
  await user.type(screen.getByLabelText('Clave de API'), 'fictional');
  await user.click(screen.getByRole('button', { name: 'Claude' }));
  const password = screen.getByLabelText('Clave de API') as HTMLInputElement;
  expect(password.type).toBe('password');
  expect(password.value).toBe('');
  await user.type(screen.getByLabelText('ID del modelo'), 'sample-model');
  await user.type(password, 'fictional-private-value');
  expect(manageSource).not.toHaveBeenCalled();
  await user.click(screen.getByRole('button', { name: 'Conectar Claude' }));
  expect(manageSource).toHaveBeenCalledWith({
    action: 'connect',
    provider: 'claude',
    target: 'sample-model',
    secret: 'fictional-private-value',
  });
  expect(password.value).toBe('');
  expect((await screen.findByRole('alert')).textContent).not.toContain('fictional');
  await user.click(screen.getByRole('button', { name: 'Gmail' }));
  await user.click(screen.getByRole('button', { name: 'Usar contraseña de aplicación' }));
  await user.type(screen.getByLabelText('Correo de Google'), 'sample@example.invalid');
  await user.type(screen.getByLabelText('Contraseña de aplicación'), 'example');
  await user.click(screen.getByRole('button', { name: 'Conectar Gmail' }));
  expect(manageSource).toHaveBeenLastCalledWith({
    action: 'connect',
    provider: 'gmail',
    target: 'sample@example.invalid',
    secret: 'example',
  });
  expect(screen.queryByRole('dialog')).toBeNull();
});

test.each(['slack', 'gmail', 'googlechat', 'teams', 'mattermost', 'agents'] as const)(
  '%s is read only, refresh is explicit and disconnect needs confirmation',
  async (provider) => {
    const { api, user, manageSource } = session(provider);
    render(
      <AppProvider api={api} clock={clock} lang="en">
        <Window />
      </AppProvider>,
    );
    await screen.findByText(provider === 'agents' ? /You only read the session here/ : /Read only/);
    expect(document.querySelector('textarea')).toBeNull();
    const open = async () => {
      await user.click(screen.getByRole('button', { name: 'Connections' }));
      await user.click(
        screen.getByRole('button', {
          name: {
            slack: /^Slack/,
            gmail: /^Gmail/,
            googlechat: /^Google Chat/,
            teams: /^Teams/,
            mattermost: /^Mattermost/,
            agents: /^Claude Code · Codex/,
          }[provider],
        }),
      );
    };
    await open();
    expect(manageSource).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(manageSource).toHaveBeenCalledWith({ action: 'refresh', provider });
    await open();
    await user.click(screen.getByRole('button', { name: 'Disconnect' }));
    expect(manageSource).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole('button', { name: 'Confirm disconnect' }));
    expect(manageSource).toHaveBeenLastCalledWith({ action: 'disconnect', provider });
  },
);

test.each([
  ['Google Chat', 'Google', 'googlechat'],
  ['Teams', 'Microsoft', 'teams'],
  ['Gmail', 'Google', 'gmail'],
] as const)('OAuth for %s needs no chat ID and starts on click', async (name, company, provider) => {
  const { api, user, manageSource } = session();
  api.oauthClients = async () => ({ [provider]: 'sample-id' });
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Conectar fuente' }));
  await user.click(screen.getByRole('button', { name }));
  await screen.findByDisplayValue('sample-id');
  expect(screen.queryByLabelText('ID de la conversación')).toBeNull();
  expect(manageSource).not.toHaveBeenCalled();
  await user.click(screen.getByRole('button', { name: 'Continuar con ' + company }));
  expect(manageSource).toHaveBeenCalledWith({ provider, action: 'oauth', clientId: 'sample-id' });
});

test('Google registration import ignores endpoints and rejects web credentials', async () => {
  const { api, user, manageSource } = session();
  render(
    <AppProvider api={api} clock={clock} lang="en">
      <Window />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Connect a source' }));
  await user.click(screen.getByRole('button', { name: 'Google Chat' }));
  const upload = screen.getByLabelText('Import Google Cloud JSON');
  const file = (type: string) =>
    new File(
      [
        JSON.stringify({
          [type]: {
            client_id: 'sample.apps.googleusercontent.com',
            client_secret: 'fictional',
            token_uri: 'https://example.invalid',
          },
        }),
      ],
      'sample.json',
      { type: 'application/json' },
    );
  await user.upload(upload, file('web'));
  await screen.findByRole('alert');
  expect(manageSource).not.toHaveBeenCalled();
  await user.upload(upload, file('installed'));
  await screen.findByDisplayValue('sample.apps.googleusercontent.com');
  await user.click(screen.getByRole('button', { name: 'Continue with Google' }));
  expect(manageSource).toHaveBeenCalledWith({
    provider: 'googlechat',
    action: 'oauth',
    clientId: 'sample.apps.googleusercontent.com',
    secret: 'fictional',
  });
});

test('the native window defaults to local agents and hides API key entry', async () => {
  const { api, manageSource, user } = session();
  api.agentClients = vi.fn(async () => ({ codex: true, claude: true, folders: true }));
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Conectar fuente' }));
  expect(screen.queryByLabelText('Clave de API')).toBeNull();
  await user.click(screen.getByRole('button', { name: /Abrir hilos/ }));
  await screen.findByText('ChatGPT');
  expect(screen.getAllByRole('button', { name: 'Nuevo hilo' })).toHaveLength(2);
  expect(screen.getAllByRole('button', { name: 'Retomar' })).toHaveLength(2);
  expect(manageSource).not.toHaveBeenCalled();
});

test('Mattermost sends the chosen server only on explicit authorization', async () => {
  const { api, manageSource, user } = session();
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Conectar fuente' }));
  await user.click(screen.getByRole('button', { name: 'Mattermost' }));
  await user.type(screen.getByLabelText('Servidor de Mattermost'), 'https://chat.example.invalid');
  expect(manageSource).not.toHaveBeenCalled();
  await user.click(screen.getByRole('button', { name: 'Continuar con Mattermost' }));
  expect(manageSource).toHaveBeenCalledWith({
    provider: 'mattermost',
    action: 'oauth',
    clientId: '',
    target: 'https://chat.example.invalid',
  });
});

test('a registered Slack client lists channels after OAuth without a channel ID', async () => {
  const { api, manageSource, user } = session();
  api.oauthClients = async () => ({ slack: 'sample-id' });
  let offer: (rooms: [string, string][]) => void = () => {};
  api.onRooms = (cb) => {
    offer = cb;
    return () => {};
  };
  let finish: () => void = () => {};
  manageSource
    .mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
          offer([['C123456', 'sample']]);
        }),
    )
    .mockImplementationOnce(async () => finish());
  render(
    <AppProvider api={api} clock={clock} lang="en">
      <Window />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Connect a source' }));
  await user.click(screen.getByRole('button', { name: 'Slack' }));
  await screen.findByDisplayValue('sample-id');
  await user.click(screen.getByRole('button', { name: 'Continue with Slack' }));
  await user.click(await screen.findByRole('button', { name: 'Add channel' }));
  expect(manageSource).toHaveBeenLastCalledWith({ provider: 'slack', action: 'select', target: 'C123456' });
});

test('reply controls follow the grant even when the account ID stays the same', async () => {
  const { api } = session('mattermost', true);
  render(
    <AppProvider api={api} clock={clock} lang="en">
      <Window />
    </AppProvider>,
  );
  expect(await screen.findByRole('textbox', { name: /Reply/ })).toBeTruthy();
  expect(screen.queryByText(/Read only/)).toBeNull();
});

test('the menu panel also hides the composer for read-only connections', async () => {
  const { api } = session('mattermost');
  render(
    <AppProvider api={api} clock={clock} lang="en">
      <Panel />
    </AppProvider>,
  );
  await screen.findByText(/Read only/);
  expect(document.querySelector('textarea')).toBeNull();
});

test('an expired account signs in again without disconnecting', async () => {
  const { api, user, manageSource } = session('mattermost');
  const snapshot = api.snapshot;
  api.snapshot = async () => {
    const s = await snapshot();
    return { ...s, sources: s.sources.map((x) => ({ ...x, status: 'needsReauth' as const })) };
  };
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  await user.click(await screen.findByRole('button', { name: 'Conexiones' }));
  await user.click(screen.getByRole('button', { name: /^Mattermost/ }));
  await user.click(screen.getByRole('button', { name: 'Volver a autorizar' }));
  await user.type(screen.getByLabelText('Servidor de Mattermost'), 'https://chat.example.org');
  manageSource.mockRejectedValueOnce('other_account');
  await user.click(screen.getByRole('button', { name: 'Continuar con Mattermost' }));
  expect(manageSource).toHaveBeenCalledWith(expect.objectContaining({ action: 'oauth', target: 'https://chat.example.org' }));
  expect(await screen.findByRole('alert')).toHaveProperty('textContent', expect.stringContaining('otra cuenta'));
  expect(manageSource).not.toHaveBeenCalledWith(expect.objectContaining({ action: 'disconnect' }));
});

test('hostile text from a source is shown, never run', async () => {
  const { api } = session('mattermost');
  const text = '<img src=x onerror="window.pwned=1"><a href="javascript:window.pwned=1">x</a>';
  const snapshot = api.snapshot;
  api.snapshot = async () => {
    const s = await snapshot();
    return { ...s, groups: s.groups.map((g) => ({ ...g, rows: g.rows.map((r) => ({ ...r, title: text, preview: text })) })) };
  };
  const conversation = api.conversation;
  api.conversation = async (id) => {
    const d = await conversation(id);
    return { ...d, topic: text, messages: d.messages.map((m) => ({ ...m, author: text, text })) };
  };
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  expect((await screen.findAllByText(text)).length).toBeGreaterThan(1);
  expect(document.querySelector('img[src="x"], a[href^="javascript"]')).toBeNull();
  expect('pwned' in window).toBe(false);
});
