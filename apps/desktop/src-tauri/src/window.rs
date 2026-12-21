// SPDX-License-Identifier: GPL-3.0-or-later
//! The full window. It exists only while open: closing it destroys it and frees its webview. The
//! Dock icon shows only while it is open.

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// The window label of the full window.
pub const LABEL: &str = "main";

/// Opens the full window, or brings it forward, optionally on one conversation.
pub fn open(app: &AppHandle, conversation: Option<String>) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(LABEL) {
        if let Some(id) = conversation {
            app.emit_to(LABEL, "acoro://open-conversation", id)?;
        }
        w.unminimize()?;
        w.show()?;
        w.set_focus()?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Regular)?;

    let mut url = String::from("index.html?view=window");
    if let Some(id) = conversation {
        url.push_str("&c=");
        url.push_str(&encode(&id));
    }
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("Sielio Inbox")
        .inner_size(1080.0, 700.0)
        .min_inner_size(760.0, 480.0)
        .center();
    // The toolbar is the title bar: the traffic lights sit in it, centered on its 46pt height.
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(18.0, 23.0));
    let w = builder.build()?;
    w.set_focus()?;
    Ok(())
}

/// After the window is gone, Sielio Inbox lives only in the menu bar again.
pub fn closed(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Percent-encodes a conversation id for the window URL.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn ids_survive_the_url() {
        assert_eq!(super::encode("laura"), "laura");
        assert_eq!(super::encode("mm:canal/1 2"), "mm%3Acanal%2F1%202");
    }
}
