//! Sandboxed Python. The only crate that depends on the sandbox engine.

mod admission;
mod drive;
mod engine;
mod extract;
mod files;
mod heap;
mod network;
#[cfg(test)]
mod raw_guest;
mod shared;
mod slots;
mod tools;

pub use engine::EryxSandbox;
pub use extract::{RuntimeFiles, extract_runtime};
pub use network::{NameResolver, NetworkEnvironment};
pub use shared::load_shared;

/// The runtime archive this build embeds. `None` unless `make sandbox-runtime`
/// ran for the target before the build.
pub fn embedded_runtime() -> Option<&'static [u8]> {
    #[cfg(sandbox_runtime)]
    let archive: Option<&[u8]> = Some(include_bytes!(env!("SANDBOX_RUNTIME_ARCHIVE")));
    #[cfg(not(sandbox_runtime))]
    let archive = None;
    archive
}
