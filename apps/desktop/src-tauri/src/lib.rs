// SPDX-License-Identifier: GPL-3.0-or-later
//! Sielio Inbox's resident app: the mark in the menu bar, the panel under it, and the full window on
//! demand.

mod agents;
mod commands;
mod inbox;
mod mark;
mod panel;
mod tray;
mod window;
mod words;

use tauri::{Manager, RunEvent, WindowEvent};

/// Starts Sielio Inbox.
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());

    let app = builder
        .plugin(
            tauri::plugin::Builder::<_, ()>::new("stay-local")
                .on_navigation(|_, url| window::is_local(url))
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            agents::agent_clients,
            agents::agent_start,
            agents::agent_input,
            agents::agent_resize,
            agents::agent_close,
            inbox::manage_source,
            inbox::oauth_clients,
            inbox::sielio,
            inbox::snapshot,
            inbox::conversation,
            inbox::reply,
            inbox::done,
            inbox::snooze,
            inbox::reopen,
            inbox::respond_approval,
            inbox::retry_send,
            inbox::search,
            inbox::defer_rest_of_day,
            inbox::undo_defer,
            inbox::set_moment_override,
            inbox::origin,
            inbox::open_origin,
            commands::locale,
            commands::open_window,
            commands::hide_panel,
            commands::fit_panel,
            commands::panel_painted,
            commands::report,
        ])
        .setup(|app| {
            // Sielio Inbox lives in the menu bar: no Dock icon until the window opens.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = app.handle();
            app.manage(agents::Agents::default());
            tray::create(handle)?;
            inbox::start(handle)?;
            panel::create(handle)?;
            // Development checks: ACORO_SHOW_PANEL=1 opens the panel at launch.
            if std::env::var_os("ACORO_SHOW_PANEL").is_some() {
                panel::show_without_anchor(handle);
            }
            Ok(())
        })
        .on_window_event(|w, event| {
            if w.label() != window::LABEL {
                return;
            }
            let sessions = w.state::<agents::Agents>();
            match event {
                WindowEvent::CloseRequested { api, .. } if sessions.running() => {
                    api.prevent_close();
                    let _ = w.hide();
                    window::closed(w.app_handle());
                }
                WindowEvent::Destroyed => {
                    sessions.clear();
                    window::closed(w.app_handle());
                }
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("Sielio Inbox could not start");

    app.run(|handle, event| {
        if matches!(event, RunEvent::Exit) {
            handle.state::<agents::Agents>().clear();
        }
        // Closing the window does not quit: Sielio Inbox stays in the menu bar.
        if let RunEvent::ExitRequested {
            api, code: None, ..
        } = event
        {
            api.prevent_exit();
        }
    });
}
