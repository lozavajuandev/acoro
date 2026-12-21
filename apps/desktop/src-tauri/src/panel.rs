// SPDX-License-Identifier: GPL-3.0-or-later
//! The panel under the mark. On macOS it is a non-activating NSPanel: it opens over any app, even
//! one in full screen, takes the keyboard without pulling that app's focus, and hides as soon as
//! the person clicks elsewhere. The webview stays loaded while hidden, so it opens at once.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Rect, WebviewUrl};

/// The window label of the panel.
pub const LABEL: &str = "panel";
/// The panel's width in points (DESIGN.md).
pub const WIDTH: f64 = 384.0;
/// Space between the menu bar and the panel, and between the panel and the screen edges.
const GAP: f64 = 6.0;
/// The panel is never shorter than this, so a short view still reads as a panel.
const MIN_HEIGHT: f64 = 96.0;
/// A click on the mark right after the panel hid is the same click that hid it.
const DEBOUNCE: Duration = Duration::from_millis(300);
/// Tells the panel view it just opened, so it reads the inbox again and reports when it painted.
const SHOWN: &str = "acoro://panel-shown";

/// When the panel last hid, and when the click that is opening it came.
#[derive(Default)]
pub struct PanelState {
    hidden_at: Mutex<Option<Instant>>,
    opened_at: Mutex<Option<Instant>>,
}

/// The URL of the panel view.
fn url() -> WebviewUrl {
    WebviewUrl::App("index.html?view=panel".into())
}

#[cfg(target_os = "macos")]
#[allow(
    clippy::unused_unit,
    reason = "panel_event! requires an explicit return type"
)]
mod native {
    use tauri::{AppHandle, LogicalSize, Manager};
    use tauri_nspanel::{
        CollectionBehavior, ManagerExt, PanelBuilder, PanelLevel, StyleMask, tauri_panel,
    };

    use super::{LABEL, MIN_HEIGHT, WIDTH, url};

    tauri_panel! {
        panel!(InboxPanel {
            config: {
                can_become_key_window: true,
                can_become_main_window: false,
                is_floating_panel: true
            }
        })

        panel_event!(InboxPanelEvents {
            window_did_resign_key(notification: &NSNotification) -> ()
        })
    }

    pub fn create(app: &AppHandle) -> tauri::Result<()> {
        let panel = PanelBuilder::<_, InboxPanel>::new(app, LABEL)
            .url(url())
            .title("Sielio Inbox")
            .level(PanelLevel::Status)
            // Over every space and over apps in full screen, out of the window cycle.
            .collection_behavior(
                CollectionBehavior::new()
                    .can_join_all_spaces()
                    .full_screen_auxiliary()
                    .ignores_cycle(),
            )
            .size(tauri::Size::Logical(LogicalSize::new(
                WIDTH,
                MIN_HEIGHT * 4.0,
            )))
            .has_shadow(true)
            .opaque(false)
            .hides_on_deactivate(false)
            .corner_radius(12.0)
            .with_window(|w| {
                w.decorations(false)
                    .transparent(true)
                    .visible(false)
                    .resizable(false)
                    .skip_taskbar(true)
            })
            // Typing in the panel must not take the focus from the app the person is in.
            .add_style_mask(StyleMask::empty().nonactivating_panel())
            .build()?;

        let events = InboxPanelEvents::new();
        let handle = app.clone();
        events.window_did_resign_key(move |_| super::hide(&handle));
        panel.set_event_handler(Some(events.as_ref()));
        Ok(())
    }

    pub fn show(app: &AppHandle) {
        if let Ok(panel) = app.get_webview_panel(LABEL) {
            panel.show_and_make_key();
        }
    }

    pub fn hide(app: &AppHandle) {
        if let Ok(panel) = app.get_webview_panel(LABEL) {
            panel.hide();
        }
    }

    pub fn is_visible(app: &AppHandle) -> bool {
        app.get_webview_panel(LABEL).is_ok_and(|p| p.is_visible())
    }

    /// Keeps the webview window handle reachable for sizing and placement.
    pub fn window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
        app.get_webview_window(LABEL)
    }
}

#[cfg(not(target_os = "macos"))]
mod native {
    use tauri::{AppHandle, Manager, WebviewWindowBuilder, WindowEvent};

    use super::{LABEL, MIN_HEIGHT, WIDTH, url};

    // Elsewhere the panel is a borderless window that stays on top and hides when it loses focus.
    pub fn create(app: &AppHandle) -> tauri::Result<()> {
        let window = WebviewWindowBuilder::new(app, LABEL, url())
            .title("Sielio Inbox")
            .inner_size(WIDTH, MIN_HEIGHT * 4.0)
            .decorations(false)
            .transparent(true)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .build()?;
        let handle = app.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::Focused(false) = event {
                super::hide(&handle);
            }
        });
        Ok(())
    }

    pub fn show(app: &AppHandle) {
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }

    pub fn hide(app: &AppHandle) {
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.hide();
        }
    }

    pub fn is_visible(app: &AppHandle) -> bool {
        app.get_webview_window(LABEL)
            .is_some_and(|w| w.is_visible().unwrap_or(false))
    }

    pub fn window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
        app.get_webview_window(LABEL)
    }
}

/// Creates the hidden panel at startup.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    app.manage(PanelState::default());
    native::create(app)
}

/// Shows the panel, or hides it if it is open. `anchor` is the mark's place in the menu bar.
pub fn toggle(app: &AppHandle, anchor: Rect, click: PhysicalPosition<f64>) {
    if native::is_visible(app) {
        hide(app);
        return;
    }
    let state = app.state::<PanelState>();
    let just_hid = state
        .hidden_at
        .lock()
        .map(|t| t.is_some_and(|t| t.elapsed() < DEBOUNCE))
        .unwrap_or(false);
    if just_hid {
        return;
    }
    opening(app);
    place(app, anchor, click);
    native::show(app);
    let _ = app.emit_to(LABEL, SHOWN, ());
}

/// Notes when the panel started to open, to measure how long it takes.
fn opening(app: &AppHandle) {
    if let Ok(mut t) = app.state::<PanelState>().opened_at.lock() {
        *t = Some(Instant::now());
    }
}

/// The panel view painted after opening: logs how long that took since the click. The plan's
/// goal is under 150 ms (phase 0, test S1).
pub fn painted(app: &AppHandle) {
    let since = app
        .state::<PanelState>()
        .opened_at
        .lock()
        .ok()
        .and_then(|mut t| t.take());
    if let Some(since) = since {
        tracing::info!(ms = since.elapsed().as_secs_f64() * 1000.0, "panel open");
    }
}

/// Shows the panel at the top right of the main screen, for development checks.
pub fn show_without_anchor(app: &AppHandle) {
    opening(app);
    if let (Some(w), Ok(Some(m))) = (native::window(app), app.primary_monitor()) {
        let scale = m.scale_factor();
        let area = m.work_area();
        let x =
            f64::from(area.position.x) + f64::from(area.size.width) - (WIDTH + GAP * 2.0) * scale;
        let y = f64::from(area.position.y) + GAP * scale;
        let _ = w.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    }
    native::show(app);
    let _ = app.emit_to(LABEL, SHOWN, ());
}

pub fn hide(app: &AppHandle) {
    if let Ok(mut t) = app.state::<PanelState>().hidden_at.lock() {
        *t = Some(Instant::now());
    }
    native::hide(app);
}

/// Centers the panel under the mark, inside the screen's work area.
fn place(app: &AppHandle, anchor: Rect, click: PhysicalPosition<f64>) {
    let Some(w) = native::window(app) else { return };
    let monitor = app
        .monitor_from_point(click.x, click.y)
        .ok()
        .flatten()
        .or_else(|| w.current_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let scale = m.scale_factor();
    let at = anchor.position.to_physical::<f64>(scale);
    let size = anchor.size.to_physical::<f64>(scale);
    let area = m.work_area();
    let width = WIDTH * scale;
    let left = f64::from(area.position.x) + GAP * scale;
    let right = f64::from(area.position.x) + f64::from(area.size.width) - GAP * scale - width;
    let x = (at.x + size.width / 2.0 - width / 2.0).clamp(left, right.max(left));
    // Right under the menu bar, which the work area already leaves out.
    let y = (at.y + size.height).max(f64::from(area.position.y)) + GAP * scale;
    let _ = w.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

/// Gives the panel the height of what it shows, never taller than the screen below it.
pub fn fit(app: &AppHandle, height: f64) {
    let Some(w) = native::window(app) else { return };
    let mut room = f64::INFINITY;
    if let (Ok(Some(m)), Ok(top)) = (w.current_monitor(), w.outer_position()) {
        let area = m.work_area();
        let bottom = f64::from(area.position.y) + f64::from(area.size.height);
        room = (bottom - f64::from(top.y)) / m.scale_factor() - GAP;
    }
    let h = height.max(MIN_HEIGHT).min(room.max(MIN_HEIGHT));
    let _ = w.set_size(LogicalSize::new(WIDTH, h));
    tracing::debug!(asked = height, height = h, frame = ?w.outer_size().ok(), at = ?w.outer_position().ok(), "panel fitted");
}
