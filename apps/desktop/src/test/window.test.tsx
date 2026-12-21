// SPDX-License-Identifier: GPL-3.0-or-later
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, test } from 'vitest';
import { AppProvider } from '../lib/app';
import { createMockApi } from '../lib/mock';
import { Window } from '../views/Window';

function setup() {
  const fixed = new Date(2026, 11, 18, 15, 24).getTime();
  const clock = () => new Date(fixed);
  const api = createMockApi(clock, { sendDelays: [0, 0] });
  const user = userEvent.setup();
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Window />
    </AppProvider>,
  );
  return { api, user };
}

describe('window', () => {
  test('lists the inbox by group and shows why a conversation is there', async () => {
    setup();
    const nav = await screen.findByRole('navigation', { name: 'Filtros' });
    expect(within(nav).getByRole('button', { name: /Bandeja/ }).getAttribute('aria-pressed')).toBe('true');
    expect(await screen.findByRole('heading', { name: 'Diseño' })).toBeTruthy();
    expect(screen.getByText('Por qué está aquí: Te mencionó en un canal.')).toBeTruthy();
  });

  test('search finds words with or without accents', async () => {
    const { user } = setup();
    await user.type(await screen.findByRole('searchbox', { name: 'Buscar en todo' }), 'diseno');
    expect(await screen.findByRole('heading', { name: 'Diseño' })).toBeTruthy();
    await user.clear(screen.getByRole('searchbox'));
    await user.type(screen.getByRole('searchbox'), 'arriendo');
    expect(await screen.findByRole('heading', { name: 'Contrato de arriendo' })).toBeTruthy();
  });

  test('done moves on, and the conversation waits under Hechas', async () => {
    const { user } = setup();
    await screen.findByRole('heading', { name: 'Diseño' });
    await user.keyboard('e');
    expect(await screen.findByText('Hecho: Laura Méndez')).toBeTruthy();
    expect(await screen.findByRole('heading', { name: 'Contrato de arriendo' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: /Hechas/ }));
    expect(await screen.findByRole('heading', { name: 'Diseño' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Reabrir' }));
    expect(await screen.findByRole('textbox', { name: 'Responder a Laura Méndez' })).toBeTruthy();
  });
});

describe('window when the inbox cannot be read', () => {
  test('says so in the list, never all clear', async () => {
    const fixed = new Date(2026, 11, 18, 15, 24).getTime();
    const clock = () => new Date(fixed);
    const mock = createMockApi(clock, { sendDelays: [0, 0] });
    const api = { ...mock, snapshot: () => Promise.reject(new Error('locked')) };
    render(
      <AppProvider api={api} clock={clock} lang="es">
        <Window />
      </AppProvider>,
    );
    const list = await screen.findByRole('region', { name: 'Conversaciones' });
    expect(await within(list).findByText('Sielio Inbox no pudo leer tu bandeja.')).toBeTruthy();
    expect(within(list).getByRole('button', { name: 'Reintentar' })).toBeTruthy();
    expect(screen.queryByText('Todo al día.')).toBeNull();
  });
});
