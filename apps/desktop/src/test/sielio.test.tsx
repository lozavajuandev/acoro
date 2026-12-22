// SPDX-License-Identifier: GPL-3.0-or-later
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { expect, test, vi } from 'vitest';
import { AppProvider } from '../lib/app';
import type { Person, SielioAction } from '../lib/api';
import { createMockApi } from '../lib/mock';
import { Panel } from '../views/Panel';
import { Window } from '../views/Window';

const clock = () => new Date(2026, 11, 18, 15, 24);
const sample: Person = { id: '1', name: 'Ñandú Sample', email: 'sample@example.invalid' };

/** The app with nothing connected, and an account that answers as each test says. */
function desk(answers: Partial<Record<SielioAction, () => Promise<Person | null>>> = {}, view = <Window />) {
  const base = createMockApi(clock);
  const sielio = vi.fn((action: SielioAction) => answers[action]?.() ?? Promise.resolve(null));
  const manageSource = vi.fn(async () => {});
  const snapshot = async () => ({ ...(await base.snapshot()), sources: [], groups: [], held: [], done: [] });
  render(
    <AppProvider api={{ ...base, snapshot, manageSource, sielio }} clock={clock} lang="es">
      {view}
    </AppProvider>,
  );
  return { sielio, manageSource, user: userEvent.setup() };
}
const calls = (sielio: ReturnType<typeof desk>['sielio'], action: SielioAction) =>
  sielio.mock.calls.filter(([a]) => a === action).length;

test('the account is optional and starts only on click', async () => {
  const { sielio, manageSource, user } = desk({ enter: async () => sample });
  await screen.findByRole('button', { name: 'Conectar fuente' });
  await user.click(screen.getByRole('button', { name: 'Crear cuenta de Sielio' }));
  const dialog = screen.getByRole('dialog', { name: 'Cuenta de Sielio' });
  expect(dialog.textContent).toContain('Es opcional');
  expect(dialog.querySelector('input')).toBeNull();
  expect(calls(sielio, 'enter')).toBe(0);
  await user.click(screen.getByRole('button', { name: 'Crear cuenta o entrar' }));
  await screen.findByText(sample.email);
  await user.click(screen.getByRole('button', { name: /Cerrar/ }));
  const me = screen.getByRole('button', { name: 'Cuenta de Sielio, Ñandú Sample' });
  expect(me.textContent).toBe('ÑÑandú Sample');
  expect(manageSource).not.toHaveBeenCalled();
});

test('a repeated sign-in replaces the first and cancelling leaves no error', async () => {
  const ends: ((why: string) => void)[] = [];
  const { sielio, user } = desk({
    enter: () => {
      ends.at(-1)?.('cancelled');
      return new Promise((_, reject) => ends.push(reject));
    },
    cancel: async () => {
      ends.at(-1)!('cancelled');
      return null;
    },
  });
  await user.click(await screen.findByRole('button', { name: 'Crear cuenta de Sielio' }));
  await user.click(screen.getByRole('button', { name: 'Crear cuenta o entrar' }));
  await user.click(await screen.findByRole('button', { name: 'Abrir otra vez' }));
  expect(calls(sielio, 'enter')).toBe(2);
  expect(screen.getByRole('status').textContent).toBe('Termina en el navegador.');
  await user.click(screen.getByRole('button', { name: 'Cancelar' }));
  await screen.findByRole('button', { name: 'Crear cuenta o entrar' });
  expect(screen.queryByRole('alert')).toBeNull();
});

test('a session closed on the web is told, and one without connection stays', async () => {
  let why = 'network';
  const { user } = desk({ read: async () => sample, check: () => Promise.reject(why) });
  const me = await screen.findByRole('button', { name: /Ñandú Sample/ });
  await user.click(me);
  await screen.findByText(sample.email);
  expect(screen.queryByRole('alert')).toBeNull();
  await user.click(screen.getByRole('button', { name: /Cerrar/ }));
  why = 'closed';
  await user.click(me);
  expect((await screen.findByRole('alert')).textContent).toContain('se cerró desde tu cuenta');
  expect(screen.queryByText(sample.email)).toBeNull();
});

test('signing out asks nothing else and a failure keeps the person in', async () => {
  const leave = vi.fn(async (): Promise<Person | null> => null).mockRejectedValueOnce('vault');
  const { user } = desk({ read: async () => sample, check: async () => sample, leave });
  await user.click(await screen.findByRole('button', { name: /Ñandú Sample/ }));
  await user.click(screen.getByRole('button', { name: 'Salir' }));
  expect((await screen.findByRole('alert')).textContent).toContain('llavero');
  expect(screen.getByText(sample.email)).toBeTruthy();
  await user.click(screen.getByRole('button', { name: 'Salir' }));
  await screen.findByRole('button', { name: 'Crear cuenta o entrar' });
});

test('the menu panel and the demo never touch the account', async () => {
  const { sielio } = desk({}, <Panel />);
  await screen.findByRole('button', { name: 'Abrir Inbox' });
  await waitFor(() => expect(sielio).not.toHaveBeenCalled());
  expect(createMockApi(clock)).not.toHaveProperty('sielio');
});
