// SPDX-License-Identifier: GPL-3.0-or-later
// The sessions of Claude Code and Codex: seen in Inbox, and answered from here or where they run.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, test, vi } from 'vitest';
import type { Api, Origin, SourceRequest } from '../lib/api';
import { AppProvider } from '../lib/app';
import { createMockApi } from '../lib/mock';
import type { ConversationRow, MessageView } from '../lib/types';
import { Panel } from '../views/Panel';
import { Window } from '../views/Window';

const clock = () => new Date(2026, 11, 18, 15, 24);

/** One session waits, another works and a third one is over. Nothing else needs the person. */
function sessions(connected = true, status: 'connected' | 'offline' = 'connected') {
  const base = createMockApi(clock);
  const openOrigin = vi.fn(async (_id: string) => {});
  const manageSource = vi.fn(async (_req: SourceRequest) => {});
  const origins: Record<string, Origin> = {
    codex: { app: 'T3 Code', resume: false, reply: true },
    claude: { app: null, resume: false, reply: false },
    over: { app: null, resume: true, reply: true },
  };
  const mine = (row: ConversationRow): ConversationRow => ({
    ...row,
    accountId: 'live-agents',
    approval: null,
    reason: 'agentWaiting',
    ...(row.id === 'claude' ? { channel: 'Ajustar portada · tienda-web', agentState: 'working', lamp: 'off' } : {}),
  });
  const over = (row: ConversationRow): ConversationRow => ({
    ...mine(row),
    id: 'over',
    title: 'Claude Code',
    channel: 'Revisar pagos · api (studio)',
    agentState: 'ended',
    lamp: 'off',
  });
  const api: Api = {
    ...base,
    openOrigin,
    manageSource,
    origin: async (id) => origins[id],
    oauthClients: async () => ({ agents: connected ? 'studio' : null }),
    agentClients: async () => ({ codex: true, claude: true, folders: true }),
    async snapshot() {
      const s = await base.snapshot();
      const name = 'Claude Code · Codex';
      return {
        ...s,
        sources: connected
          ? [{ accountId: 'live-agents', source: 'agent', name, status, canReply: true, open: 2, lit: true }]
          : [],
        groups: s.groups.map((g) => {
          if (!connected || g.kind !== 'agents') return { ...g, rows: [] };
          const rows = g.rows.map(mine);
          return { ...g, rows: rows.length ? [...rows, over(g.rows[0])] : rows };
        }),
      };
    },
    async conversation(id) {
      const d = await base.conversation(id === 'over' ? 'claude' : id);
      return { ...d, row: id === 'over' ? over(d.row) : mine(d.row) };
    },
  };
  return { api, origins, openOrigin, manageSource, user: userEvent.setup() };
}
const show = (api: Api, view: 'panel' | 'window', lang: 'es' | 'en' = 'es') =>
  render(
    <AppProvider api={api} clock={clock} lang={lang}>
      {view === 'panel' ? <Panel /> : <Window />}
    </AppProvider>,
  );

test('the sidebar names the agents, and each one lists its sessions', async () => {
  const { api, user } = sessions();
  show(api, 'window');
  const nav = await screen.findByRole('navigation', { name: 'Filtros' });
  const codex = await within(nav).findByRole('button', { name: /^Codex/ });
  const claude = within(nav).getByRole('button', { name: /^Claude Code/ });
  // The account that reads them is not a line of its own.
  expect(within(nav).queryByText(/·|T3/)).toBeNull();
  // Codex waits. Claude Code works, so its lamp stays off.
  expect(codex.querySelector('.lamp.on')).toBeTruthy();
  expect(claude.querySelector('.lamp.on')).toBeNull();

  await user.click(claude);
  expect(claude.getAttribute('aria-pressed')).toBe('true');
  const list = screen.getByRole('region', { name: 'Conversaciones' });
  const lines = within(list).getAllByRole('button');
  expect(lines).toHaveLength(2);
  // Among the sessions of one agent, the session names the line, and its project says where.
  expect(lines[0].querySelector('.who b')!.textContent).toBe('Ajustar portada');
  expect(lines[0].querySelector('.who i')!.textContent).toContain('tienda-web');
  expect(within(lines[0]).getByText('Trabajando')).toBeTruthy();
  expect(lines[1].querySelector('.who i')!.textContent).toContain('api (studio)');

  await user.click(codex);
  await screen.findByRole('heading', { name: 'api-pedidos' });
  // The line stays when its last session is done.
  await user.keyboard('e');
  await screen.findByRole('button', { name: 'Deshacer' });
  expect(within(nav).getByRole('button', { name: 'Codex' })).toBeTruthy();
});

test('a session that is over stays under its agent, out of the inbox and the panel', async () => {
  const { api } = sessions();
  const { unmount } = show(api, 'window');
  const inbox = await screen.findByRole('button', { name: /^Bandeja/ });
  expect(await within(inbox).findByText('2')).toBeTruthy();
  const list = screen.getByRole('region', { name: 'Conversaciones' });
  expect(within(list).queryByText(/Revisar pagos/)).toBeNull();
  unmount();
  show(api, 'panel');
  await screen.findByText('Un agente te espera.');
  expect(screen.queryByText(/Revisar pagos/)).toBeNull();
});

test('a session is answered from here only when its program takes the message', async () => {
  const { api, origins, openOrigin, user } = sessions();
  const reply = vi.spyOn(api, 'reply');
  show(api, 'window', 'en');
  const list = await screen.findByRole('region', { name: 'Conversations' });
  await user.click(await within(list).findByRole('button', { name: /api-pedidos/ }));
  const button = await screen.findByRole('button', { name: 'Open T3 Code' });
  expect(button.dataset.key).toBe('O');
  // Before anything leaves, it says where it goes. Sending is the first action.
  const field = screen.getByRole('textbox', { name: 'Reply to Codex' });
  expect(document.getElementById(field.getAttribute('aria-describedby')!)!.textContent).toMatch(/T3 Code hands it to the agent/);
  expect(screen.getByRole('button', { name: 'Send' }).className).toContain('p');
  expect(button.className).not.toContain('p');
  await user.type(field, 'Sí, ábrelo');
  expect(reply).not.toHaveBeenCalled();
  await user.keyboard('{Meta>}{Enter}{/Meta}');
  expect(reply).toHaveBeenCalledExactlyOnceWith('codex', 'Sí, ábrelo');
  expect(openOrigin).not.toHaveBeenCalled();
  await user.click(button);
  await user.keyboard('o');
  expect(openOrigin.mock.calls).toEqual([['codex'], ['codex']]);
  await screen.findByText(/T3 Code is open/);
  // Open in some terminal: nothing here would write in it at the same time.
  await user.click(within(list).getByRole('button', { name: /Ajustar portada/ }));
  await screen.findByText('You only read the session here. Answer where it is open.');
  expect(document.querySelector('.conv textarea')).toBeNull();
  expect(screen.queryByRole('button', { name: /^Open T3|^Resume/ })).toBeNull();
  openOrigin.mockClear();
  await user.keyboard('o');
  expect(openOrigin).not.toHaveBeenCalled();
  // An app that takes no messages from others.
  origins.codex = { app: 'ChatGPT', resume: false, reply: false };
  await user.click(within(list).getByRole('button', { name: /api-pedidos/ }));
  await screen.findByText('You only read the session here. Answer in ChatGPT.');
  expect(document.querySelector('.conv textarea')).toBeNull();
});

test('a message that did not leave says why, and goes again only when the person asks', async () => {
  const { api, user } = sessions();
  const read = api.conversation;
  const retry = vi.spyOn(api, 'retrySend').mockResolvedValue();
  let state: Pick<MessageView, 'outbox' | 'trouble'> = { outbox: 'failed', trouble: 't3' };
  api.conversation = async (id) => {
    const d = await read(id);
    return { ...d, messages: [...d.messages, { id: 'mine', author: '', fromMe: true, sentAt: clock().toISOString(), text: 'Sí', ...state }] };
  };
  const { unmount } = show(api, 'window');
  await screen.findByText(/No se envió\. T3 Code no lo recibió/);
  await user.click(screen.getByRole('button', { name: 'Reintentar' }));
  expect(retry).toHaveBeenCalledExactlyOnceWith('mine');
  unmount();
  // Nobody knows whether it arrived: the person looks before it goes again.
  state = { outbox: 'unconfirmed', trouble: 'network' };
  const { unmount: close } = show(api, 'window');
  await screen.findByText(/Mira la sesión antes de reintentar/);
  expect(screen.getByRole('button', { name: 'Reintentar' })).toBeTruthy();
  close();
  // A word this version does not know is never shown as it came.
  state = { outbox: 'failed', trouble: 'kaboom at 0x7f' };
  show(api, 'window');
  expect((await screen.findByText(/No se envió/)).textContent).not.toContain('kaboom');
});

test('a channel says in which thread the answer lands, and a direct chat does not need it', async () => {
  const api = createMockApi(clock);
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  const list = await screen.findByRole('region', { name: 'Conversaciones' });
  const rows = (await api.snapshot()).groups.flatMap((g) => g.rows).filter((r) => r.source === 'mattermost');
  const channel = rows.find((r) => r.channel)!;
  await pick(list, channel.id);
  await screen.findByText(`Se publica en ${channel.channel}, en el hilo del último mensaje de ${channel.title}.`);
  const direct = rows.find((r) => !r.channel);
  if (direct) {
    await pick(list, direct.id);
    await screen.findByRole('textbox', { name: `Responder a ${direct.title}` });
    expect(screen.queryByText(/Se publica en/)).toBeNull();
  }
});
const pick = (list: HTMLElement, id: string) => userEvent.click(list.querySelector(`[data-id="${id}"]`)!);

test('a session that began in a terminal goes on in one of Inbox', async () => {
  const { api, user } = sessions();
  show(api, 'window');
  const nav = await screen.findByRole('navigation', { name: 'Filtros' });
  await user.click(await within(nav).findByRole('button', { name: /^Claude Code/ }));
  await user.click(screen.getByRole('button', { name: /Revisar pagos/ }));
  await screen.findByText(/La sesión terminó o se detuvo/);
  await user.click(await screen.findByRole('button', { name: 'Retomar aquí' }));
  const tab = await screen.findByRole('button', { name: 'Revisar pagos · api (studio)' });
  expect(tab.getAttribute('aria-pressed')).toBe('true');
});

test('the list of sessions says who waits, who works and whether a computer is missing', async () => {
  const { api, user } = sessions(true, 'offline');
  show(api, 'window');
  await user.click(await screen.findByRole('button', { name: 'Hilos de agentes' }));
  const items = within(screen.getByRole('list')).getAllByRole('listitem');
  expect(items).toHaveLength(3);
  const busy = items.find((li) => li.textContent?.includes('Ajustar portada'))!;
  expect(within(busy).getByText('Trabajando')).toBeTruthy();
  expect(busy.querySelector('.lamp.on')).toBeNull();
  expect(items.find((li) => li.textContent?.includes('api-pedidos'))!.querySelector('.lamp.on')).toBeTruthy();
  await screen.findByText(/Un equipo no responde/);
  await user.click(within(items[2]).getByRole('button'));
  await screen.findByRole('heading', { name: 'Revisar pagos · api (studio)' });
});

test('the panel counts only the agents that wait', async () => {
  const { api, openOrigin, user } = sessions();
  show(api, 'panel');
  await screen.findByText('Un agente te espera.');
  await user.click(screen.getByRole('button', { name: /api-pedidos/ }));
  await screen.findByRole('button', { name: 'Abrir T3 Code' });
  await user.keyboard('o');
  expect(openOrigin).toHaveBeenCalledExactlyOnceWith('codex');
  openOrigin.mockRejectedValue('missing_app');
  await user.keyboard('o');
  await screen.findByText('No encontramos T3 Code en este equipo.');
});

test('the sessions are read only when the person says so, and without a password', async () => {
  const { api, manageSource, user } = sessions(false);
  show(api, 'window');
  await user.click(await screen.findByRole('button', { name: 'Hilos de agentes' }));
  await user.click(screen.getByRole('button', { name: 'Ver mis sesiones' }));
  const dialog = screen.getByRole('dialog');
  expect(dialog.querySelector('input[type="password"]')).toBeNull();
  const names = within(dialog).getByLabelText(/Otros equipos/) as HTMLInputElement;
  expect(manageSource).not.toHaveBeenCalled();
  await user.type(names, ' studio ');
  manageSource.mockRejectedValueOnce('machine');
  await user.click(within(dialog).getByRole('button', { name: 'Ver mis sesiones' }));
  expect(manageSource).toHaveBeenCalledWith({ action: 'connect', provider: 'agents', target: 'studio', secret: '' });
  expect((await screen.findByRole('alert')).textContent).toContain('ssh');
  await user.click(within(dialog).getByRole('button', { name: 'Ver mis sesiones' }));
  // It ends in the list of sessions.
  await screen.findByRole('heading', { name: 'Hilos de agentes' });
  expect(screen.queryByRole('dialog')).toBeNull();
});

test('the person changes the computers without disconnecting', async () => {
  const { api, manageSource, user } = sessions();
  show(api, 'window');
  await user.click(await screen.findByRole('button', { name: 'Hilos de agentes' }));
  await user.click(screen.getByRole('button', { name: 'Elegir equipos' }));
  const names = (await screen.findByDisplayValue('studio')) as HTMLInputElement;
  await user.clear(names);
  await user.click(screen.getByRole('button', { name: 'Guardar equipos' }));
  expect(manageSource).toHaveBeenCalledExactlyOnceWith({ action: 'connect', provider: 'agents', target: '', secret: '' });
});
