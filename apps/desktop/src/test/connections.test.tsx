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
function session(provider?: Provider) {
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
        sources: provider ? [{ ...s.sources[0], accountId }] : [],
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

test.each(['slack', 'gmail', 'googlechat', 'teams'] as const)(
  '%s is read only, refresh is explicit and disconnect needs confirmation',
  async (provider) => {
    const { api, user, manageSource } = session(provider);
    render(
      <AppProvider api={api} clock={clock} lang="en">
        <Window />
      </AppProvider>,
    );
    await screen.findByText(/Read only/);
    expect(document.querySelector('textarea')).toBeNull();
    const open = async () => {
      await user.click(screen.getByRole('button', { name: 'Connections' }));
      await user.click(
        screen.getByRole('button', {
          name: { slack: /^Slack/, gmail: /^Gmail/, googlechat: /^Google Chat/, teams: /^Teams/ }[provider],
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
