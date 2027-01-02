//! Drives a local headless Chromium over the DevTools protocol.
//!
//! [`Browsers`] keeps one browser process per conversation, each with an empty
//! profile of its own. [`Session`] is one such browser and its single tab. See
//! `docs/adr/adr-0030-built-in-browser.md`.

mod cdp;
mod find;
mod guard;
mod pool;
mod proxy;
mod session;
mod snapshot;

pub use find::find_browser;
pub use pool::{Browsers, Lease};
pub use session::{Page, Session};
