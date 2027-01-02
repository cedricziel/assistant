//! DevTools protocol connection: NUL-separated JSON over a pair of pipes.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use tracing::debug;

const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest message to read. A page decides how large some of them get.
const MAX_MESSAGE_BYTES: u64 = 64 * 1024 * 1024;

type Answer = oneshot::Sender<Result<Value, String>>;
/// The calls waiting for an answer, `None` once the browser is gone.
type Pending = Arc<Mutex<Option<HashMap<u64, Answer>>>>;

/// An event the browser sent.
#[derive(Debug)]
pub(crate) struct Event {
    pub method: String,
    pub params: Value,
}

/// Sends commands. Clones share the connection.
#[derive(Clone)]
pub(crate) struct Cdp {
    /// `None` hangs up.
    commands: mpsc::UnboundedSender<Option<Vec<u8>>>,
    pending: Pending,
    next_id: Arc<AtomicU64>,
    session_id: Option<String>,
}

impl Cdp {
    /// Talk over `reader` and `writer`. Events arrive on the returned receiver,
    /// which ends when the browser does.
    pub fn connect(
        reader: impl AsyncRead + Send + Unpin + 'static,
        mut writer: impl AsyncWrite + Send + Unpin + 'static,
    ) -> (Self, mpsc::UnboundedReceiver<Event>) {
        let (commands, mut outgoing) = mpsc::unbounded_channel::<Option<Vec<u8>>>();
        let (events_tx, events) = mpsc::unbounded_channel();
        let pending: Pending = Arc::new(Mutex::new(Some(HashMap::new())));

        tokio::spawn(async move {
            while let Some(Some(mut message)) = outgoing.recv().await {
                message.push(0);
                if writer.write_all(&message).await.is_err() || writer.flush().await.is_err() {
                    break;
                }
            }
        });

        let waiting = pending.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(reader);
            let mut message = Vec::new();
            loop {
                let mut limited = (&mut reader).take(MAX_MESSAGE_BYTES);
                // Ends the connection at the end, an error or the limit.
                if limited.read_until(0, &mut message).await.is_err() || message.pop() != Some(0) {
                    break;
                }
                dispatch(&message, &waiting, &events_tx);
                message.clear();
            }
            // Fails every call still waiting, and later ones.
            lock(&waiting).take();
        });

        let cdp = Self {
            commands,
            pending,
            next_id: Arc::new(AtomicU64::new(1)),
            session_id: None,
        };
        (cdp, events)
    }

    /// The same connection, with commands going to the attached `session_id`.
    pub fn for_session(&self, session_id: &str) -> Self {
        Self {
            session_id: Some(session_id.to_string()),
            ..self.clone()
        }
    }

    /// Hang up, which makes the browser exit.
    pub fn close(&self) {
        let _ = self.commands.send(None);
    }

    /// Whether the browser is gone.
    pub fn is_closed(&self) -> bool {
        lock(&self.pending).is_none()
    }

    /// Run `method` and wait for its result.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut command = json!({"id": id, "method": method, "params": params});
        if let Some(session_id) = &self.session_id {
            command["sessionId"] = json!(session_id);
        }
        let (tx, rx) = oneshot::channel();
        let gone = || anyhow!("the browser is no longer running");
        lock(&self.pending)
            .as_mut()
            .ok_or_else(gone)?
            .insert(id, tx);
        let _forget = Forget(&self.pending, id);
        self.commands
            .send(Some(serde_json::to_vec(&command)?))
            .map_err(|_| gone())?;
        match tokio::time::timeout(CALL_TIMEOUT, rx).await {
            Ok(Ok(Ok(result))) => Ok(result),
            Ok(Ok(Err(message))) => bail!("{message}"),
            Ok(Err(_)) => Err(gone()),
            Err(_) => Err(anyhow!("the browser did not answer"))
                .with_context(|| format!("{method} timed out")),
        }
    }
}

/// Drops the entry of a call nobody waits for any more.
struct Forget<'a>(&'a Pending, u64);

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        if let Some(pending) = lock(self.0).as_mut() {
            pending.remove(&self.1);
        }
    }
}

fn dispatch(message: &[u8], pending: &Pending, events: &mpsc::UnboundedSender<Event>) {
    let Ok(mut message) = serde_json::from_slice::<Value>(message) else {
        debug!("unreadable DevTools message");
        return;
    };
    if let Some(id) = message["id"].as_u64() {
        let Some(waiting) = lock(pending).as_mut().and_then(|p| p.remove(&id)) else {
            return;
        };
        let result = match message.get("error") {
            Some(error) => Err(error["message"]
                .as_str()
                .unwrap_or("unknown DevTools error")
                .to_string()),
            None => Ok(message["result"].take()),
        };
        let _ = waiting.send(result);
    } else if let Some(method) = message["method"].as_str() {
        let _ = events.send(Event {
            method: method.to_string(),
            params: message["params"].take(),
        });
    }
}

/// Lock `mutex`; the data stays valid even if a holder panicked.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use tokio::io::{DuplexStream, duplex};

    use super::*;

    fn connected() -> (
        Cdp,
        mpsc::UnboundedReceiver<Event>,
        DuplexStream,
        DuplexStream,
    ) {
        let (reader, browser_out) = duplex(4096);
        let (writer, browser_in) = duplex(4096);
        let (cdp, events) = Cdp::connect(reader, writer);
        (cdp, events, browser_in, browser_out)
    }

    async fn read_command(browser_in: &mut DuplexStream) -> Value {
        let mut bytes = Vec::new();
        loop {
            match browser_in.read_u8().await.unwrap() {
                0 => return serde_json::from_slice(&bytes).unwrap(),
                byte => bytes.push(byte),
            }
        }
    }

    async fn send(browser_out: &mut DuplexStream, message: Value) {
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        browser_out.write_all(&bytes).await.unwrap();
    }

    #[tokio::test]
    async fn answers_reach_the_call_that_asked_even_out_of_order() {
        let (cdp, _events, mut browser_in, mut browser_out) = connected();
        let page = cdp.for_session("s1");
        let browser = async {
            let first = read_command(&mut browser_in).await;
            let second = read_command(&mut browser_in).await;
            assert_eq!(first["sessionId"], "s1");
            for command in [second, first] {
                let result = json!({"echo": command["method"]});
                send(
                    &mut browser_out,
                    json!({"id": command["id"], "result": result}),
                )
                .await;
            }
        };
        let (a, b, ()) = tokio::join!(
            page.call("A", json!({})),
            page.call("B", json!({})),
            browser
        );
        assert_eq!(a.unwrap()["echo"], "A");
        assert_eq!(b.unwrap()["echo"], "B");
    }

    #[tokio::test]
    async fn an_error_answer_fails_the_call_with_its_message() {
        let (cdp, _events, mut browser_in, mut browser_out) = connected();
        let browser = async {
            let id = read_command(&mut browser_in).await["id"].clone();
            send(
                &mut browser_out,
                json!({"id": id, "error": {"message": "no such node"}}),
            )
            .await;
        };
        let (result, ()) = tokio::join!(cdp.call("A", json!({})), browser);
        assert_eq!(result.unwrap_err().to_string(), "no such node");
    }

    #[tokio::test]
    async fn events_arrive_and_end_with_the_browser() {
        let (cdp, mut events, _browser_in, mut browser_out) = connected();
        send(
            &mut browser_out,
            json!({"method": "Page.loaded", "params": {"x": 1}}),
        )
        .await;
        let event = events.recv().await.unwrap();
        assert_eq!(
            (event.method.as_str(), &event.params["x"]),
            ("Page.loaded", &json!(1))
        );

        let call = cdp.call("A", json!({}));
        let hang_up = async {
            tokio::task::yield_now().await;
            drop(browser_out);
        };
        let (result, ()) = tokio::join!(call, hang_up);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("no longer running")
        );
        assert!(events.recv().await.is_none());

        // A later call fails at once.
        assert!(cdp.is_closed());
        let late = tokio::time::timeout(Duration::from_secs(5), cdp.call("B", json!({}))).await;
        assert!(late.unwrap().is_err());
    }
}
