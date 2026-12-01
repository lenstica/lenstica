//! What is on this machine: the accounts it can act as, its repositories,
//! applications, containers, virtual machines and extensions.
//!
//! An inventory, not a check. Lenses judge what is risky; assets say what
//! there is, so the window, the CLI and AI agents can show it, and the window
//! can link each asset to the findings about it. Everything is read locally
//! and nothing is sent anywhere. Credentials are never read for their value:
//! an identity is an account's name and where its key is kept, never the key.

mod applications;
mod containers;
mod discover;
mod engines;
mod extensions;
mod identities;
mod machines;
mod model;
mod parse;
mod permissions;
mod repositories;
mod vocabulary;

pub use discover::discover;
pub use model::{Discovery, Kind};
// Only the app (the window) uses these.
#[cfg(feature = "tray")]
pub use discover::start_engine;
#[cfg(feature = "tray")]
pub use model::settings_pane;
