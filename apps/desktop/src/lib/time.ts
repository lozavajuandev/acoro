// SPDX-License-Identifier: GPL-3.0-or-later
// Times as the views say them: "5 min", "el lunes a las 9:00", "Monday at 9:00 AM".

import type { Lang, Strings } from './i18n';

const MINUTE = 60_000;
const DAY = 86_400_000;

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
const daysBetween = (a: Date, b: Date) => Math.round((startOfDay(b).getTime() - startOfDay(a).getTime()) / DAY);

/** How long ago something happened, in the row's short form. */
export function ago(iso: string, now: Date, t: Strings): string {
  const then = new Date(iso);
  const mins = Math.floor((now.getTime() - then.getTime()) / MINUTE);
  if (mins < 1) return t.ago.now;
  if (mins < 60) return t.ago.min(mins);
  const days = daysBetween(then, now);
  if (days === 0) return t.ago.h(Math.floor(mins / 60));
  if (days === 1) return t.ago.yesterday;
  return t.ago.d(days);
}

export function clock(d: Date, lang: Lang): string {
  return new Intl.DateTimeFormat(lang === 'es' ? 'es' : 'en-US', { hour: 'numeric', minute: '2-digit' }).format(d);
}

/** "hoy", "mañana", "el lunes" or "el 5 de enero"; "today", "tomorrow", "Monday" or "January 5". */
export function dayLabel(d: Date, now: Date, lang: Lang, t: Strings): string {
  const days = daysBetween(now, d);
  const locale = lang === 'es' ? 'es' : 'en-US';
  if (days === 0) return t.day.today;
  if (days === 1) return t.day.tomorrow;
  if (days === -1) return t.ago.yesterday;
  if (days > 1 && days < 7) return t.day.on(new Intl.DateTimeFormat(locale, { weekday: 'long' }).format(d));
  return t.day.date(new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'long' }).format(d));
}

/** "el lunes a las 9:00" or "Monday at 9:00 AM". */
export function whenLabel(d: Date, now: Date, lang: Lang, t: Strings): string {
  return t.at(dayLabel(d, now, lang, t), clock(d, lang), d.getHours());
}

// Provisional defaults, the same ones the core uses until the owner decides them (plan, section 9):
// rest from 19:00 to 08:00 and on weekends; what waits goes to the next workday at 09:00.
const REST_STARTS = 19;
const REST_ENDS = 8;
const DEFER_HOUR = 9;
const isWorkday = (d: Date) => d.getDay() !== 0 && d.getDay() !== 6;

function nextWorkdayAt(now: Date, hour: number, allowToday: boolean): Date {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate(), hour);
  if (allowToday && isWorkday(d) && d > now) return d;
  do d.setDate(d.getDate() + 1);
  while (!isWorkday(d));
  return d;
}

/** When the current rest ends. */
export function restEnds(now: Date): Date {
  return nextWorkdayAt(now, REST_ENDS, now.getHours() < REST_ENDS);
}

/** Where snoozed and deferred conversations go by default: the next workday at 09:00. */
export function nextWorkday(now: Date): Date {
  return nextWorkdayAt(now, DEFER_HOUR, false);
}

/** True when the next workday is after a weekend. */
export function weekendAhead(now: Date): boolean {
  return nextWorkday(now).getTime() - startOfDay(now).getTime() > 2 * DAY;
}

export const isResting = (now: Date) => !isWorkday(now) || now.getHours() >= REST_STARTS || now.getHours() < REST_ENDS;
