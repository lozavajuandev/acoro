// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from 'vitest';
import { reveal } from '../lib/reveal';

test('a command shows what it hides and keeps the rest', () => {
  expect(reveal('ls\n\t-la "niño 👍"')).toBe('ls\n\t-la "niño 👍"');
  expect(reveal('rm \u202egpj\u200b\r')).toBe('rm ⟨U+202E⟩gpj⟨U+200B⟩⟨U+000D⟩');
  expect(reveal('a\u00a0b\u{e0041}')).toBe('a⟨U+00A0⟩b⟨U+E0041⟩');
});
