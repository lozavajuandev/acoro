// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, test } from 'vitest';
import { STRINGS, detectLang } from '../lib/i18n';

const keys = (o: object): string[] =>
  Object.entries(o)
    .flatMap(([k, v]) => (v && typeof v === 'object' ? keys(v).map((n) => `${k}.${n}`) : [k]))
    .sort();

describe('strings', () => {
  test('Spanish and English have the same keys', () => {
    expect(keys(STRINGS.en)).toEqual(keys(STRINGS.es));
  });

  test('the summary counts people and agents in words', () => {
    const { es, en } = STRINGS;
    expect(es.summary(3, 2)).toBe('Tres personas y dos agentes te esperan.');
    expect(es.summary(1, 0)).toBe('Una persona te espera.');
    expect(es.summary(0, 1)).toBe('Un agente te espera.');
    expect(es.summary(12, 0)).toBe('12 personas te esperan.');
    expect(en.summary(3, 2)).toBe('Three people and two agents are waiting for you.');
    expect(en.summary(1, 0)).toBe('One person is waiting for you.');
  });

  test('Spanish contracts "a el" into "al"', () => {
    const { es } = STRINGS;
    expect(es.deferred(4, 'el lunes a las 9:00')).toBe('Cuatro conversaciones pasaron al lunes a las 9:00.');
    expect(es.canWait(1, 'mañana a las 9:00')).toBe('Una conversación puede esperar a mañana a las 9:00.');
    expect(es.moveTo('el lunes')).toBe('Pasar al lunes');
    expect(es.moveTo('mañana')).toBe('Pasar a mañana');
  });

  test('the rest of the inbox fits in one sentence', () => {
    expect(STRINGS.es.restSummary({ newsletters: 1, channels: 2, groups: 1, other: 0 })).toBe(
      'Un boletín, dos canales sin mención y un grupo',
    );
    expect(STRINGS.en.restSummary({ newsletters: 2, channels: 0, groups: 0, other: 1 })).toBe('Two newsletters and one conversation');
  });

  test('a reply is never called sent before the core says so', () => {
    expect(STRINGS.es.sendState('queued', 'Laura')).toBe('En cola para Laura');
    expect(STRINGS.es.sendState('sent', 'Laura')).toBe('Enviado a Laura');
    expect(STRINGS.en.sendState('failed', 'Laura')).toBe('Not sent to Laura');
  });

  test('the language follows the system', () => {
    expect(detectLang('es-CO')).toBe('es');
    expect(detectLang('en-US')).toBe('en');
    expect(detectLang('fr-FR')).toBe('en');
  });
});
