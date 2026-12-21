// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef } from 'react';
import { arrive, paint, type Mood } from '../lib/landscape';
import { reducedMotion } from '../lib/app';

/** The calm landscape. With `arriving`, its lines scan out from the horizon once. */
export function Scene({ mood, short, arriving }: { mood: Mood; short?: boolean; arriving?: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const cv = ref.current;
    if (!cv || typeof cv.getContext !== 'function' || !cv.getContext('2d')) return;
    // Repaints for a resize or a theme change keep the current point of the arrival.
    let t = arriving && !reducedMotion() ? 0 : 1;
    const draw = () => paint(cv, mood, t);
    const stop =
      t < 1
        ? arrive((v) => {
            t = v;
            draw();
          })
        : (draw(), () => {});
    const ro = new ResizeObserver(draw);
    ro.observe(cv);
    const scheme = matchMedia('(prefers-color-scheme: dark)');
    scheme.addEventListener('change', draw);
    return () => {
      stop();
      ro.disconnect();
      scheme.removeEventListener('change', draw);
    };
  }, [mood, arriving]);
  return (
    <div className={short ? 'scene short' : 'scene'} aria-hidden="true">
      <canvas ref={ref} />
    </div>
  );
}
