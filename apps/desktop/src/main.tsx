// SPDX-License-Identifier: GPL-3.0-or-later
// Entry point. Inside the app each window loads one view: ?view=panel or ?view=window. In a plain
// browser the page shows both side by side, with fictional data.

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { api as coreApi, inTauri, type Api } from './lib/api';
import { AppProvider } from './lib/app';
import { Panel } from './views/Panel';
import { Preview } from './views/Preview';
import { Window } from './views/Window';
import './styles/app.css';

const params = new URLSearchParams(location.search);
const view = params.get('view');

// Development: errors in a view reach the terminal that runs the app.
if (import.meta.env.DEV && inTauri()) {
  const report = (message: string) =>
    import('@tauri-apps/api/core').then(({ invoke }) => invoke('report', { message })).catch(() => {});
  addEventListener('error', (e) => void report(`${e.message} (${e.filename}:${e.lineno})`));
  addEventListener('unhandledrejection', (e) => void report(`unhandled: ${String(e.reason)}`));
}

async function start() {
  let clock = () => new Date();
  let api: Api;
  if (inTauri()) {
    api = await coreApi();
  } else {
    // Review links for the fictional day: ?at=2026-12-18T18:30, ?moment=rest, ?clear=1.
    const at = params.get('at');
    if (at && !Number.isNaN(Date.parse(at))) {
      const fixed = Date.parse(at);
      clock = () => new Date(fixed);
    }
    const { createMockApi } = await import('./lib/mock');
    api = createMockApi(clock);
    const moment = params.get('moment');
    if (moment === 'work' || moment === 'close' || moment === 'rest') await api.setMomentOverride(moment);
    if (params.get('clear') === '1') {
      const s = await api.snapshot();
      for (const g of s.groups) if (g.kind !== 'rest') for (const r of g.rows) await api.done(r.id);
    }
  }
  // ?theme=dark and ?lang=en pin the appearance and the language.
  const theme = params.get('theme');
  if (theme === 'light' || theme === 'dark') document.documentElement.dataset.theme = theme;
  const lang = params.get('lang');
  document.documentElement.dataset.view = view === 'panel' || view === 'window' ? view : 'preview';

  createRoot(document.getElementById('root')!).render(
    <StrictMode>
      <AppProvider api={api} clock={clock} lang={lang === 'es' || lang === 'en' ? lang : undefined}>
        {view === 'panel' ? <Panel /> : view === 'window' ? <Window initial={params.get('c')} /> : <Preview />}
      </AppProvider>
    </StrictMode>,
  );
}

void start();
