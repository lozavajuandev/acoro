// SPDX-License-Identifier: GPL-3.0-or-later
//! The item in the menu bar. A click opens the panel under it; a secondary click opens a short
//! menu to open the window or quit.

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::mark::{self, Mark};
use crate::{panel, window, words};

const ID: &str = "acoro";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let w = words::get();
    let open = MenuItem::with_id(app, "open", w.open_window, true, Some("CmdOrCtrl+O"))?;
    let quit = MenuItem::with_id(app, "quit", w.quit, true, Some("CmdOrCtrl+Q"))?;
    let menu = Menu::with_items(app, &[&open, &PredefinedMenuItem::separator(app)?, &quit])?;

    TrayIconBuilder::with_id(ID)
        .icon_templated(mark::image(Mark::Idle))
        .tooltip(w.all_clear)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            // Menu bar items answer on mouse down, like the system's own.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Down,
                rect,
                position,
                ..
            } = event
            {
                panel::toggle(tray.app_handle(), rect, position);
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => {
                panel::hide(app);
                if let Err(err) = window::open(app, None) {
                    tracing::error!(%err, "could not open the window");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Updates the mark and its accessible label.
pub fn show(app: &AppHandle, waiting: u32, resting: bool) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let w = words::get();
    let (mark, label) = if resting {
        (Mark::Rest, w.resting.to_string())
    } else if waiting > 0 {
        (Mark::Waiting, (w.waiting)(waiting))
    } else {
        (Mark::Idle, w.all_clear.to_string())
    };
    let _ = tray.set_icon_templated(Some(mark::image(mark)));
    let _ = tray.set_tooltip(Some(label));
}
