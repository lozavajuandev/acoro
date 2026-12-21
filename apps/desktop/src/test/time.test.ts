// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, test } from 'vitest';
import { STRINGS } from '../lib/i18n';
import { isResting, nextWorkday, restEnds, weekendAhead, whenLabel } from '../lib/time';

// Friday 18 December 2026, local time.
const friday = (h: number, m = 0) => new Date(2026, 11, 18, h, m);

describe('time', () => {
  test('what waits goes to the next workday at 9:00', () => {
    expect(nextWorkday(friday(15, 24))).toEqual(new Date(2026, 11, 21, 9));
    expect(nextWorkday(new Date(2026, 11, 16, 10))).toEqual(new Date(2026, 11, 17, 9));
  });

  test('rest runs from 19:00 to 8:00 and through the weekend', () => {
    expect(isResting(friday(15, 24))).toBe(false);
    expect(isResting(friday(21, 40))).toBe(true);
    expect(isResting(new Date(2026, 11, 19, 12))).toBe(true);
    expect(isResting(new Date(2026, 11, 21, 7, 59))).toBe(true);
    expect(restEnds(friday(21, 40))).toEqual(new Date(2026, 11, 21, 8));
    expect(restEnds(new Date(2026, 11, 17, 6))).toEqual(new Date(2026, 11, 17, 8));
  });

  test('times read naturally in both languages', () => {
    const now = friday(15, 24);
    const monday = new Date(2026, 11, 21, 9);
    expect(whenLabel(monday, now, 'es', STRINGS.es)).toBe('el lunes a las 9:00');
    expect(whenLabel(monday, now, 'en', STRINGS.en)).toMatch(/^Monday at 9:00\sAM$/);
    expect(whenLabel(new Date(2026, 11, 19, 1), now, 'es', STRINGS.es)).toBe('mañana a la 1:00');
    expect(whenLabel(new Date(2026, 11, 19, 13), now, 'es', STRINGS.es)).toBe('mañana a las 13:00');
  });

  test('a weekend lies ahead only on Friday', () => {
    expect(weekendAhead(friday(18, 30))).toBe(true);
    expect(weekendAhead(new Date(2026, 11, 16, 18, 30))).toBe(false);
  });
});
