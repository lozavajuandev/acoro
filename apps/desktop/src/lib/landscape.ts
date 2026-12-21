// SPDX-License-Identifier: GPL-3.0-or-later
// The landscape of the calm moments: the family's ridge and lake, engraved as horizontal gray
// lines. A thicker line is more shadow; the sky stays clean. Same engine as docs/boceto.html.

export type Mood = 'day' | 'dusk' | 'night';

type Run = [x: number, y: number, len: number, th: number];
type Wave = [x: number, y: number, len: number, th: number, phase: number];
interface Layer {
  lines: Run[];
  water: Wave[];
  glints: Run[];
  stars: [number, number][];
  sky: Path2D;
  hz: number;
  col: number;
}

const rand = (seed: number) => () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
const smooth = (v: number) => {
  v = Math.max(0, Math.min(1, v));
  return v * v * (3 - 2 * v);
};
const crags = (x: number) =>
  0.026 * Math.sin(39 * x) + 0.015 * Math.sin(71 * x) + 0.009 * Math.sin(153 * x) + 0.005 * Math.sin(373 * x) + 0.003 * Math.cos(617 * x);
const bump = (x: number, c: number, k: number) => Math.exp(-Math.pow((x - c) * k, 2));

/** The tall hill on the right, a far ridge and a near one; between them, a valley for the sun. */
export function crest(x: number): number {
  const t = (x - 0.5) / 0.3;
  if (t < 0) return 0.625 - 0.02 * t;
  if (t > 1) {
    const e = t - 1;
    return 0.24 + 0.58 * ((e * e) / (e + 0.055) + 0.008 * Math.sin(48 * e));
  }
  return 0.625 - 0.385 * t + 0.015 * Math.sin(4 * Math.PI * t) + 0.004 * Math.sin(10 * Math.PI * t);
}
const far = (x: number) => 0.55 - 0.07 * bump(x, 0.14, 8) - 0.04 * bump(x, 0.58, 7) + 0.1 * bump(x, 0.36, 9) + 0.5 * crags(x);
const near = (x: number) => 0.63 - 0.035 * bump(x, 0.22, 10) + 0.03 * bump(x, 0.36, 10) + 0.4 * crags(1.4 * x + 7);

/**
 * Tone from 0 (sky) to 1 (shadow). Near hills weigh more than the far ridge, and the crest of the
 * tall hill keeps a thin line of light. The folds run at frequency k, tied to the line pitch.
 */
export function tone(x: number, v: number, k: number): number {
  if (v >= near(x)) return 0.5 + 0.08 * Math.sin(17 * x + 3) + 0.05 * Math.sin(47 * x + 1);
  if (v >= far(x)) return 0.24 + 0.04 * Math.sin(29 * x + 1);
  const h = v - crest(x);
  if (h < 0) return 0;
  const u = x + h * 0.31 + 0.02 * Math.sin(19 * x + 7 * h);
  const folds = 0.5 + 0.34 * Math.sin(k * u) + 0.16 * Math.sin(1.8 * k * u + 4 * h);
  return 0.05 + (0.16 + 0.5 * folds) * smooth(h / 0.06);
}

const cache = new Map<string, Layer>();

function layer(mood: Mood, W: number, H: number, dpr: number): Layer {
  const key = `${mood}|${W}|${H}`;
  const hit = cache.get(key);
  if (hit) return hit;
  const hz = Math.round(H * 0.66);
  const p = 3 * dpr;
  const q = dpr / 4;
  const wr = rand(311);
  const col = W * (mood === 'night' ? 0.3 : 0.36);
  // A fold of the hill measures five line steps, whatever the width.
  const k = W / (5 * p);
  const min = 3 * dpr;
  const edge = (x: number) => smooth(x / 0.12) * smooth((1 - x) / 0.08);
  const lines: Run[] = [];
  const water: Wave[] = [];
  const glints: Run[] = [];
  const stars: [number, number][] = [];
  const sky = new Path2D();
  sky.moveTo(0, 0);
  for (let i = 0; i <= W; i++) {
    const x = i / W;
    sky.lineTo(i, Math.min(crest(x), far(x), near(x)) * H);
  }
  sky.lineTo(W, 0);
  sky.closePath();
  // Hills: each line is cut into runs of equal thickness. A run under three pixels does not stay
  // loose: next to another run it takes that run's thickness, alone it disappears, and such a gap closes.
  for (let y = p / 2; y < hz; y += p) {
    const runs: Run[] = [];
    let run: Run | null = null;
    for (let i = 0; i <= W; i++) {
      const th = i < W ? Math.round((tone(i / W, y / H, k) * edge(i / W) * p * 0.8) / q) * q : 0;
      if (run && run[3] === th) {
        run[2]++;
        continue;
      }
      if (run) runs.push(run);
      run = [i, y, 1, th];
    }
    runs.forEach((r, n) => {
      if (r[2] >= min) return;
      const a = runs[n - 1];
      const b = runs[n + 1];
      const ia = !!a && a[3] > 0;
      const ib = !!b && b[3] > 0;
      if (r[3] > 0) r[3] = ia ? a[3] : ib ? b[3] : 0;
      else if (ia && ib) r[3] = Math.min(a[3], b[3]);
    });
    let last: Run | null = null;
    for (const r of runs) {
      if (last && last[3] === r[3] && last[0] + last[2] === r[0]) {
        last[2] += r[2];
        continue;
      }
      if (r[3] > 0) lines.push(r);
      last = r;
    }
  }
  // Lake: broken lines that spread apart toward the front and reflect the hills.
  const R = H * 0.1;
  for (let n = 1; ; n++) {
    const y = hz + p * (n + n * n * 0.06);
    if (y > H - dpr) break;
    const depth = (y - hz) / (H - hz);
    const mv = (hz - (y - hz) * 1.3) / H;
    for (let x = wr() * 8 * dpr; x < W; ) {
      const len = (8 + wr() * 64 * (1 - depth * 0.5)) * dpr;
      const mid = Math.min(1, (x + len / 2) / W);
      const th = (0.45 + 1.1 * tone(mid, mv, n)) * dpr * edge(mid) * (1 - depth * 0.25);
      if (th > 0.15) water.push([x, y, len, th, wr() * 6.283]);
      x += len + (3 + wr() * 18 * (1 + depth)) * dpr;
    }
    for (let g = 0; g < 2; g++) {
      const gl = (0.35 + wr() * 0.65) * R * (1.1 - depth * 0.5);
      glints.push([col - gl / 2 + (wr() - 0.5) * R * 0.5, y, gl, 1.2 * dpr]);
    }
  }
  if (mood === 'night') for (let s = 0; s < 14; s++) stars.push([W * (0.06 + wr() * 0.88), hz * (0.06 + wr() * 0.5)]);
  const L = { lines, water, glints, stars, sky, hz, col };
  cache.set(key, L);
  return L;
}

/** Paints one canvas. `t` runs from 0 to 1 while the landscape arrives; 1 is the still image. */
export function paint(cv: HTMLCanvasElement, mood: Mood, t = 1): void {
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const w = cv.clientWidth;
  const h = cv.clientHeight;
  if (!w || !h) return;
  const W = Math.round(w * dpr);
  const H = Math.round(h * dpr);
  if (cv.width !== W) cv.width = W;
  if (cv.height !== H) cv.height = H;
  const g = cv.getContext('2d');
  if (!g) return;
  const L = layer(mood, W, H, dpr);
  // When everything is done, the lines leave the horizon outward and the sun rises a little.
  const e = 1 - Math.pow(2, -10 * t);
  const reach = e * H;
  const rise = (1 - e) * 10 * dpr;
  g.clearRect(0, 0, W, H);
  cv.style.color = 'var(--scene)';
  g.fillStyle = g.strokeStyle = getComputedStyle(cv).color;
  g.globalAlpha = 1;
  for (const [x, y, len, th] of L.lines) if (L.hz - y <= reach) g.fillRect(x, y - th / 2, len, th);
  for (const [x, y, len, th, ph] of L.water) if (y - L.hz <= reach) g.fillRect(x + (1 - e) * 4 * dpr * Math.sin(ph + t * 9), y - th / 2, len, th);
  for (const [x, y, len, th] of L.glints) if (y - L.hz <= reach) g.fillRect(x, y - th / 2, len, th);
  g.save();
  g.clip(L.sky);
  if (mood === 'night') {
    g.globalAlpha = 0.55;
    for (const [x, y] of L.stars) g.fillRect(x, y, dpr, dpr);
    g.globalAlpha = 1;
    // The moon is an outline, like the sun: its rim and the curve of its shadow, which cuts it
    // where the two circles cross.
    const cy = H * 0.27;
    const r = H * 0.08;
    const ox = r * 0.45;
    const oy = -r * 0.2;
    const rs = r * 0.86;
    const d = Math.hypot(ox, oy);
    const th = Math.atan2(oy, ox);
    const a = (d * d + r * r - rs * rs) / (2 * d);
    const al = Math.acos(a / r);
    const be = Math.atan2(Math.sqrt(r * r - a * a), a - d);
    g.lineWidth = 1.25 * dpr;
    g.lineJoin = 'round';
    g.beginPath();
    g.arc(L.col, cy, r, th + al, th - al);
    g.arc(L.col + ox, cy + oy, rs, th - be, th + be, true);
    g.closePath();
    g.stroke();
  } else {
    const R = H * (mood === 'dusk' ? 0.13 : 0.1);
    g.lineWidth = 1.25 * dpr;
    g.beginPath();
    g.arc(L.col, L.hz - R * (mood === 'dusk' ? 0.25 : 1.45) + rise, R, 0, 6.2832);
    g.stroke();
  }
  g.restore();
}

/** Runs the arrival: the lines scan out from the horizon over 1600 ms with an exponential ease-out. */
export function arrive(draw: (t: number) => void): () => void {
  const t0 = performance.now();
  let raf = 0;
  const step = () => {
    const t = Math.min(1, (performance.now() - t0) / 1600);
    draw(t);
    if (t < 1) raf = requestAnimationFrame(step);
  };
  step();
  return () => cancelAnimationFrame(raf);
}
