// SPDX-License-Identifier: GPL-3.0-or-later
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, test } from 'vitest';
import { AppProvider } from '../lib/app';
import { createMockApi } from '../lib/mock';
import { Panel } from '../views/Panel';

// The fictional Friday of the mockup: 15:24 is work, 18:30 the close of the day, 21:40 rest.
function setup(h = 15, m = 24) {
  const fixed = new Date(2026, 11, 18, h, m).getTime();
  const clock = () => new Date(fixed);
  const api = createMockApi(clock, { sendDelays: [0, 0] });
  const user = userEvent.setup();
  render(
    <AppProvider api={api} clock={clock} lang="es">
      <Panel standalone />
    </AppProvider>,
  );
  return { api, user };
}

const replyBox = (name: string) => screen.findByRole('textbox', { name: `Responder a ${name}` });

describe('panel during the workday', () => {
  test('says who waits, in groups, and opens the first line', async () => {
    setup();
    expect(await screen.findByText('Tres personas y dos agentes te esperan.')).toBeTruthy();
    for (const name of ['Te necesitan', 'Agentes', 'Lo demás']) expect(screen.getByRole('heading', { name: new RegExp(name) })).toBeTruthy();
    expect(await replyBox('Laura Méndez')).toBeTruthy();
    expect(screen.getByText('Conectado a cuatro fuentes')).toBeTruthy();
  });

  test('a permission shows the whole command, with two answers and no shortcut', async () => {
    setup();
    const allow = await screen.findByRole('button', { name: 'Permitir una vez' });
    const reject = screen.getByRole('button', { name: 'Rechazar' });
    for (const b of [allow, reject]) {
      expect(b.hasAttribute('aria-keyshortcuts')).toBe(false);
      expect(b.hasAttribute('data-key')).toBe(false);
    }
    expect(screen.getByText('git push origin arreglo-cobro-duplicado')).toBeTruthy();
    expect(screen.getByText('En ~/proyectos/tienda-web')).toBeTruthy();
  });

  test('allowing once answers the agent and clears its lamp', async () => {
    const { user } = setup();
    await user.click(await screen.findByRole('button', { name: 'Permitir una vez' }));
    expect(await screen.findByText('Permitido una vez: Claude Code sigue trabajando')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Permitir una vez' })).toBeNull();
  });

  test('J and K walk the lines and skip the permission', async () => {
    const { user } = setup();
    await replyBox('Laura Méndez');
    await user.keyboard('jj');
    expect(await replyBox('Camila Torres')).toBeTruthy();
    await user.keyboard('j');
    expect(await replyBox('Codex')).toBeTruthy();
    await user.keyboard('k');
    expect(await replyBox('Camila Torres')).toBeTruthy();
  });

  test('E settles the open line, the next one opens, and Deshacer brings it back', async () => {
    const { user } = setup();
    await replyBox('Laura Méndez');
    await user.keyboard('e');
    expect(await screen.findByText('Hecho: Laura Méndez')).toBeTruthy();
    expect(await replyBox('Andrés Ruiz')).toBeTruthy();
    expect(screen.getByText('Dos personas y dos agentes te esperan.')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Deshacer' }));
    expect(await replyBox('Laura Méndez')).toBeTruthy();
    expect(await screen.findByText('Tres personas y dos agentes te esperan.')).toBeTruthy();
  });

  test('S snoozes to the next workday', async () => {
    const { user } = setup();
    await replyBox('Laura Méndez');
    await user.keyboard('s');
    expect(await screen.findByText('Pospuesto hasta el lunes a las 9:00: Laura Méndez')).toBeTruthy();
  });

  test('a reply goes through the outbox before it is called sent', async () => {
    const { user } = setup();
    await user.type(await replyBox('Laura Méndez'), 'La reviso antes de las 4.');
    await user.keyboard('{Meta>}{Enter}{/Meta}');
    expect(await screen.findByText('Enviado a Laura Méndez')).toBeTruthy();
    expect(await screen.findByText('Dos personas y dos agentes te esperan.')).toBeTruthy();
  });

  test('when nothing waits, the landscape comes back', async () => {
    const { api } = setup();
    await screen.findByText('Tres personas y dos agentes te esperan.');
    for (const id of ['laura', 'andres', 'camila', 'claude', 'codex']) await api.done(id);
    expect(await screen.findByText('Todo al día.')).toBeTruthy();
    expect(screen.getByText('Nada te necesita ahora.')).toBeTruthy();
  });
});

describe('panel at the close of the day', () => {
  test('offers to move what can wait, keeps the permission, and can undo', async () => {
    const { user } = setup(18, 30);
    expect(await screen.findByText('Cierre del día')).toBeTruthy();
    expect(screen.getByText('Cuatro conversaciones pueden esperar al lunes a las 9:00.')).toBeTruthy();
    expect(screen.getByText('El permiso de Claude Code se queda a la vista: vence antes.')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Pasar al lunes' }));
    expect(await screen.findByText('Cuatro conversaciones pasaron al lunes a las 9:00.')).toBeTruthy();
    expect(screen.getByText('Lo demás queda para el lunes.')).toBeTruthy();
    expect(screen.getByText('Buen fin de semana.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Permitir una vez' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Deshacer' }));
    expect(await screen.findByText('Cierre del día')).toBeTruthy();
  });
});

describe('panel at rest', () => {
  test('stays quiet until the workday, and can be looked at anyway', async () => {
    const { user } = setup(21, 40);
    expect(await screen.findByText('Sielio Inbox descansa hasta el lunes a las 8:00.')).toBeTruthy();
    expect(screen.getByText('Para el lunes: tres personas y dos agentes.')).toBeTruthy();
    expect(screen.getByText('Sin avisos hasta el lunes a las 8:00')).toBeTruthy();
    await user.keyboard('e');
    await user.click(screen.getByRole('button', { name: 'Ver de todos modos' }));
    expect(await screen.findByText('Tres personas y dos agentes te esperan.')).toBeTruthy();
    expect(screen.getByText('En descanso hasta el lunes')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Volver al descanso' }));
    expect(await screen.findByText('Sielio Inbox descansa hasta el lunes a las 8:00.')).toBeTruthy();
  });
});

describe('panel when the inbox cannot be read', () => {
  // A core that does not answer until `fixed` says so.
  function broken() {
    const fixed = new Date(2026, 11, 18, 15, 24).getTime();
    const clock = () => new Date(fixed);
    const mock = createMockApi(clock, { sendDelays: [0, 0] });
    const core = { down: true };
    const api = { ...mock, snapshot: () => (core.down ? Promise.reject(new Error('locked')) : mock.snapshot()) };
    const user = userEvent.setup();
    render(
      <AppProvider api={api} clock={clock} lang="es">
        <Panel standalone />
      </AppProvider>,
    );
    return { core, user };
  }

  test('says so instead of all clear, and Reintentar reads it again', async () => {
    const { core, user } = broken();
    expect(await screen.findByText('Sielio Inbox no pudo leer tu bandeja.')).toBeTruthy();
    expect(screen.getByText('Tus mensajes siguen en cada fuente.')).toBeTruthy();
    expect(screen.queryByText('Todo al día.')).toBeNull();
    core.down = false;
    await user.click(screen.getByRole('button', { name: 'Reintentar' }));
    expect(await screen.findByText('Tres personas y dos agentes te esperan.')).toBeTruthy();
    expect(screen.queryByText('Sielio Inbox no pudo leer tu bandeja.')).toBeNull();
  });

  test('a later failure keeps the last read and says it may be old', async () => {
    const { core } = broken();
    core.down = false;
    window.dispatchEvent(new Event('focus'));
    expect(await screen.findByText('Tres personas y dos agentes te esperan.')).toBeTruthy();
    core.down = true;
    window.dispatchEvent(new Event('focus'));
    expect(await screen.findByText('No se pudo actualizar la bandeja.')).toBeTruthy();
    expect(screen.getByText('Tres personas y dos agentes te esperan.')).toBeTruthy();
  });
});
