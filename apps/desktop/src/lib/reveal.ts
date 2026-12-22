// SPDX-License-Identifier: GPL-3.0-or-later
// A command must read exactly as it will run. Characters that are invisible or that reorder the
// text around them are written out, so nobody allows something different from what they see.

const HIDDEN = /(?![\n\t ])[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Zs}\u115f\u1160\u2800\u3164\uffa0]/gu;

export const reveal = (text: string) =>
  text.replace(HIDDEN, (c) => '⟨U+' + c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0') + '⟩');
