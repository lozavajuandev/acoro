// SPDX-License-Identifier: GPL-3.0-or-later
//! The few words the shell says itself, in Spanish or English like the views.

use std::sync::OnceLock;

/// Shell strings for one language.
pub struct Words {
    pub open_window: &'static str,
    pub quit: &'static str,
    pub all_clear: &'static str,
    pub resting: &'static str,
    /// The accessible label of the mark when `n` conversations need the person.
    pub waiting: fn(u32) -> String,
}

const ES: Words = Words {
    open_window: "Abrir la ventana",
    quit: "Salir de Sielio Inbox",
    all_clear: "Sielio Inbox: todo al día",
    resting: "Sielio Inbox: en descanso",
    waiting: |n| match n {
        1 => "Sielio Inbox: una conversación te necesita".to_string(),
        n => format!("Sielio Inbox: {n} conversaciones te necesitan"),
    },
};

const EN: Words = Words {
    open_window: "Open the window",
    quit: "Quit Sielio Inbox",
    all_clear: "Sielio Inbox: all clear",
    resting: "Sielio Inbox: resting",
    waiting: |n| match n {
        1 => "Sielio Inbox: one conversation needs you".to_string(),
        n => format!("Sielio Inbox: {n} conversations need you"),
    },
};

/// The system language, as the views receive it.
pub fn locale() -> Option<String> {
    sys_locale::get_locale()
}

/// The shell's words in the system language.
pub fn get() -> &'static Words {
    static PICK: OnceLock<bool> = OnceLock::new();
    let spanish =
        *PICK.get_or_init(|| locale().is_some_and(|l| l.to_lowercase().starts_with("es")));
    if spanish { &ES } else { &EN }
}
