//! The one sandbox a server process shares between all its spaces.

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use tracing::{error, warn};

use assistant_core::CodeSandbox;
use assistant_core::types::sandbox::SandboxConfig;

use crate::EryxSandbox;

/// Load the process's sandbox. `None`, with one log line saying why, when this
/// build embeds no runtime or the runtime does not load: the server then runs
/// without `run-code`.
pub async fn load_shared(
    install_root: &Path,
    config: &SandboxConfig,
) -> Option<Arc<dyn CodeSandbox>> {
    let install_root = install_root.to_path_buf();
    let config = config.clone();
    // Loading unpacks and checks the runtime on disk, which blocks.
    let loaded =
        tokio::task::spawn_blocking(move || EryxSandbox::load(&install_root, &config)).await;
    offered(loaded.context("loading the runtime panicked").flatten())
}

fn offered(loaded: Result<Option<EryxSandbox>>) -> Option<Arc<dyn CodeSandbox>> {
    match loaded {
        Ok(Some(sandbox)) => Some(Arc::new(sandbox)),
        Ok(None) => {
            warn!("This build has no sandbox runtime, so run-code is not offered");
            None
        }
        Err(e) => {
            error!(
                error = %format_args!("{e:#}"),
                "The sandbox runtime did not load, so run-code is not offered"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use anyhow::anyhow;

    use super::*;

    #[derive(Clone, Default)]
    struct LogBuffer(Arc<Mutex<Vec<u8>>>);

    impl LogBuffer {
        fn lines(&self) -> Vec<String> {
            String::from_utf8_lossy(&self.0.lock().unwrap())
                .lines()
                .map(str::to_string)
                .collect()
        }

        /// Collect what this thread logs while the guard lives.
        fn capture(&self) -> tracing::subscriber::DefaultGuard {
            let writer = self.clone();
            tracing::subscriber::set_default(
                tracing_subscriber::fmt()
                    .with_ansi(false)
                    .with_writer(move || writer.clone())
                    .finish(),
            )
        }
    }

    impl Write for LogBuffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_build_without_a_runtime_warns_once() {
        let log = LogBuffer::default();
        let _guard = log.capture();

        assert!(offered(Ok(None)).is_none());

        let lines = log.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("WARN"), "{lines:?}");
        assert!(lines[0].contains("run-code is not offered"), "{lines:?}");
    }

    #[test]
    fn a_runtime_that_does_not_load_is_one_error_with_the_reason() {
        let log = LogBuffer::default();
        let _guard = log.capture();

        let failed = Err(anyhow!("disk full").context("cannot unpack"));
        assert!(offered(failed).is_none());

        let lines = log.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("ERROR"), "{lines:?}");
        assert!(lines[0].contains("run-code is not offered"), "{lines:?}");
        assert!(lines[0].contains("cannot unpack: disk full"), "{lines:?}");
    }

    /// Needs the embedded runtime: without it there is nothing to block on.
    #[tokio::test]
    async fn loading_leaves_the_async_thread_free() {
        if crate::embedded_runtime().is_none() {
            let _ = writeln!(std::io::stderr(), "SKIPPED: no sandbox runtime.");
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let ran = Arc::new(AtomicBool::new(false));
        let flag = ran.clone();
        tokio::spawn(async move { flag.store(true, Ordering::SeqCst) });

        let sandbox = load_shared(root.path(), &SandboxConfig::default()).await;

        assert!(sandbox.is_some());
        assert!(
            ran.load(Ordering::SeqCst),
            "another task ran while it loaded"
        );
    }

    /// Needs the embedded runtime: an install root that is a file cannot hold it.
    #[tokio::test]
    async fn an_unusable_install_root_offers_no_sandbox() {
        if crate::embedded_runtime().is_none() {
            let _ = writeln!(std::io::stderr(), "SKIPPED: no sandbox runtime.");
            return;
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        let log = LogBuffer::default();
        let _guard = log.capture();

        let sandbox = load_shared(file.path(), &SandboxConfig::default()).await;

        assert!(sandbox.is_none());
        let errors = log.lines().iter().filter(|l| l.contains("ERROR")).count();
        assert_eq!(errors, 1, "{:?}", log.lines());
    }
}
