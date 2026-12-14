//! Flow Studio RS: the `nsh-flow` studio written in pure Rust, mirroring
//! `examples/flow-studio-tsx` feature for feature (see `PARITY.md`).
//! `nsh.json` `"root"` names [`App`]; `src/main.rs` is only for `cargo run`.

mod canvas;
mod catalog;
mod events;
mod inspector;
mod node_views;
mod palette;
mod run;
mod seed;
mod shell;
mod state;
mod theme;
mod topbar;
mod ui;
mod wiretap;

use nsh_base::theme;
use nsh_core::{element::desktop::window as app_window, prelude::*};

/// The app's UI set (`nsh.json` `"rust"`).
#[native_module("flow-studio-rs/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The app's root: the whole surface, on the theme's background. On the
/// desktops it renders in the window it declares; off them the root's view
/// is the app's screen, as a phone's window is the app.
#[component]
pub fn App() -> impl IntoElement {
    let content = || {
        view()
            .flex_1()
            .flex_col()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(shell::shell())
    };

    app_window().id("main").content(content)
}
