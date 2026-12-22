// SPDX-License-Identifier: GPL-3.0-or-later
//! The full window keeps its webview while local agent sessions are running.
//! The Dock icon shows only while the window is visible.

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// The window label of the full window.
pub const LABEL: &str = "main";

/// Opens the full window, or brings it forward, optionally on one conversation.
pub fn open(app: &AppHandle, conversation: Option<String>) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Regular)?;
    if let Some(w) = app.get_webview_window(LABEL) {
        if let Some(id) = conversation {
            app.emit_to(LABEL, "acoro://open-conversation", id)?;
        }
        w.unminimize()?;
        w.show()?;
        w.set_focus()?;
        return Ok(());
    }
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

/// The windows only show the app's own pages. Links in messages or in an agent's terminal never
/// replace them with a site that could pass for Inbox.
pub fn is_local(url: &tauri::Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", _) => true,
        // Windows serves the app from here.
        ("http" | "https", Some("tauri.localhost")) => true,
        ("http", Some("localhost")) => tauri::is_dev() && url.port() == Some(1420),
        _ => false,
    }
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
    fn other_sites_never_open_inside_the_windows() {
        let local = |url: &str| super::is_local(&url.parse().unwrap());
        assert!(local("tauri://localhost/index.html?view=panel"));
        assert!(local("http://tauri.localhost/index.html"));
        for url in [
            "https://inbox.sielio.com",
            "https://tauri.localhost.example.invalid",
            "http://localhost:8080",
            "file:///etc/hosts",
            "data:text/html,hi",
            "javascript:alert(1)",
        ] {
            assert!(!local(url), "{url}");
        }
    }
    #[test]
    fn ids_survive_the_url() {
        assert_eq!(super::encode("laura"), "laura");
        assert_eq!(super::encode("mm:canal/1 2"), "mm%3Acanal%2F1%202");
    }
}
