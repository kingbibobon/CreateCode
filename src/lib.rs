//! CreateCode — the Rust + Iced remake of the CreateCode desktop client.
//!
//! The UI is a faithful port of the React/Adwaita surface: the same window
//! chrome, sidebar, chat log, composer, panels, settings and local-first
//! behaviour.  Privileged work (provider calls, files, shell, git, MCP,
//! extensions, deploy) is still owned by the Node daemon on
//! `127.0.0.1:4174`, exactly like the original app.  The agent loop, adapters
//! and conversation model live in this crate.

pub mod agent;
pub mod daemon;
pub mod model;
pub mod store;
pub mod ui;

pub use ui::App;

/// Start the desktop application.
pub fn run() -> iced::Result {
    ui::run()
}
