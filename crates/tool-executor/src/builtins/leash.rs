//! Ending everything a command started, not only its shell.
//!
//! A command leads a process group of its own. A second shell, outside that
//! group, waits on a pipe from this process and kills the group when the pipe
//! closes: the call timed out or was dropped, or this process ended, however
//! it ended. The last matters because the terminal's Ctrl+C no longer reaches
//! a command in its own group.
//!
//! Windows has no process groups: there only the command's shell is killed.

#[cfg(unix)]
pub(crate) use unix::{Leash, lead_own_group};

#[cfg(not(unix))]
pub(crate) use other::{Leash, lead_own_group};

#[cfg(unix)]
mod unix {
    use std::process::Stdio;

    use tokio::io::AsyncWriteExt;
    use tokio::process::{Child, Command};

    /// A line on stdin releases the group, the end of stdin kills it.
    const WATCH: &str = r#"read -r _ || kill -KILL -- "-$1""#;

    /// Makes `command` the leader of a new process group.
    pub(crate) fn lead_own_group(command: &mut Command) {
        command.process_group(0);
    }

    /// Kills a command's process group, unless released. Dropping it kills.
    pub(crate) struct Leash(Child);

    impl Leash {
        /// Holds the group `leader` leads. Call before waiting for `leader`.
        pub(crate) fn hold(leader: &Child) -> std::io::Result<Self> {
            let group = leader
                .id()
                .ok_or_else(|| std::io::Error::other("the command was already waited for"))?;
            Command::new("bash")
                .args(["-c", WATCH, "bash", &group.to_string()])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                // Or Ctrl+C would end the watcher along with this process.
                .process_group(0)
                .spawn()
                .map(Self)
        }

        /// Lets the group be: what the command left running stays running.
        pub(crate) async fn release(mut self) {
            if let Some(mut pipe) = self.0.stdin.take() {
                let _ = pipe.write_all(b"\n").await;
            }
            let _ = self.0.wait().await;
        }

        /// Kills the group and waits until that is done.
        pub(crate) async fn kill(mut self) {
            // Waiting closes stdin first.
            let _ = self.0.wait().await;
        }
    }
}

#[cfg(not(unix))]
mod other {
    use tokio::process::{Child, Command};

    pub(crate) fn lead_own_group(_command: &mut Command) {}

    pub(crate) struct Leash;

    impl Leash {
        pub(crate) fn hold(_leader: &Child) -> std::io::Result<Self> {
            Ok(Self)
        }

        pub(crate) async fn release(self) {}

        pub(crate) async fn kill(self) {}
    }
}
