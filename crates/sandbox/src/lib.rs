//! Sandboxed Python and shell. The only crate that depends on the sandbox engine.

mod admission;
mod drive;
mod engine;
mod extract;
mod files;
mod heap;
mod network;
mod notices;
#[cfg(test)]
mod raw_guest;
mod shared;
mod shell;
mod slots;
mod tools;

pub use engine::EryxSandbox;
pub use extract::{RuntimeFiles, ShellFiles, extract_runtime, extract_shell};
pub use network::{NameResolver, NetworkEnvironment};
pub use notices::notices;
pub use shared::load_shared;
pub use shell::SHELL_COMMANDS;

/// The runtime archive this build embeds. `None` unless `make sandbox-runtime`
/// ran for the target before the build.
pub fn embedded_runtime() -> Option<&'static [u8]> {
    #[cfg(sandbox_runtime)]
    let archive: Option<&[u8]> = Some(include_bytes!(env!("SANDBOX_RUNTIME_ARCHIVE")));
    #[cfg(not(sandbox_runtime))]
    let archive = None;
    archive
}

/// The shell archive this build embeds, as [`embedded_runtime`].
pub fn embedded_shell() -> Option<&'static [u8]> {
    #[cfg(sandbox_shell)]
    let archive: Option<&[u8]> = Some(include_bytes!(env!("SANDBOX_SHELL_ARCHIVE")));
    #[cfg(not(sandbox_shell))]
    let archive = None;
    archive
}
