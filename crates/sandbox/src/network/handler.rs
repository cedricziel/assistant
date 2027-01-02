//! Answers the guest's network requests in place of the engine's handler,
//! which sends whatever the guest writes, encrypted or not, to any port it
//! connected to.
//!
//! Anything this handler does not know is refused: a request it cannot name, a
//! handle it did not see open, and everything on a connection after one
//! refusal.

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eryx::{ConnectionManager, NetRequest, TcpError, TlsError};
use tokio::sync::mpsc;
use tracing::debug;

use super::hosts::{Hosts, Transport};

struct Connection {
    transport: Transport,
    /// Whether the handle is a TLS handle.
    tls: bool,
    refused: bool,
}

pub(super) struct Handler {
    hosts: Hosts,
    manager: ConnectionManager,
    /// The open connections, by the handle the guest holds.
    connections: HashMap<u32, Connection>,
}

impl Handler {
    pub(super) fn new(hosts: Hosts, manager: ConnectionManager) -> Self {
        Self {
            hosts,
            manager,
            connections: HashMap::new(),
        }
    }

    /// Answer requests for as long as this is polled. `busy` is set while one
    /// is being answered.
    pub(super) async fn serve(
        mut self,
        mut requests: mpsc::Receiver<NetRequest>,
        busy: Arc<AtomicBool>,
    ) -> Infallible {
        while let Some(request) = requests.recv().await {
            busy.store(true, Ordering::SeqCst);
            self.answer(request).await;
            busy.store(false, Ordering::SeqCst);
        }
        std::future::pending().await
    }

    /// A reply can fail only when the guest has given up on the request.
    async fn answer(&mut self, request: NetRequest) {
        match request {
            NetRequest::TcpConnect {
                host,
                port,
                timeout_ms,
                response_tx,
            } => {
                let _ = response_tx.send(self.connect(&host, port, timeout_ms).await);
            }
            NetRequest::TcpRead {
                handle,
                len,
                timeout_ms,
                response_tx,
            } => {
                let result = match self.plain_text(handle) {
                    Ok(()) => self.manager.tcp_read(handle, len, timeout_ms).await,
                    Err(refusal) => Err(refusal),
                };
                let _ = response_tx.send(result);
            }
            NetRequest::TcpWrite {
                handle,
                data,
                timeout_ms,
                response_tx,
            } => {
                let result = match self.plain_text(handle) {
                    Ok(()) => self.manager.tcp_write(handle, &data, timeout_ms).await,
                    Err(refusal) => Err(refusal),
                };
                let _ = response_tx.send(result);
            }
            NetRequest::TlsUpgrade {
                tcp_handle,
                hostname,
                timeout_ms,
                response_tx,
            } => {
                let result = self.upgrade(tcp_handle, &hostname, timeout_ms).await;
                let _ = response_tx.send(result);
            }
            NetRequest::TlsRead {
                handle,
                len,
                timeout_ms,
                response_tx,
            } => {
                let result = match self.encrypted(handle) {
                    Ok(()) => self.manager.tls_read(handle, len, timeout_ms).await,
                    Err(refusal) => Err(refusal),
                };
                let _ = response_tx.send(result);
            }
            NetRequest::TlsWrite {
                handle,
                data,
                timeout_ms,
                response_tx,
            } => {
                let result = match self.encrypted(handle) {
                    Ok(()) => self.manager.tls_write(handle, &data, timeout_ms).await,
                    Err(refusal) => Err(refusal),
                };
                let _ = response_tx.send(result);
            }
            // The engine's close of one kind frees the connection slot of a
            // handle of the other and leaves its stream open, so only the
            // matching kind is passed on.
            NetRequest::TcpClose { handle } => {
                if self.close(handle, false) {
                    self.manager.tcp_close(handle);
                }
            }
            NetRequest::TlsClose { handle } => {
                if self.close(handle, true) {
                    self.manager.tls_close(handle);
                }
            }
            NetRequest::CloseAll { response_tx } => {
                self.manager.close_all_connections();
                self.connections.clear();
                let _ = response_tx.send(());
            }
            // Dropping its reply channel fails the request in the guest.
            _ => debug!("refused a network request of an unknown kind"),
        }
    }

    async fn connect(&mut self, host: &str, port: u16, timeout_ms: u32) -> Result<u32, TcpError> {
        let Some(transport) = self.hosts.transport(host, port) else {
            return Err(refuse(format!("host '{host}' port {port} is not listed")));
        };
        // A request must not go out without the secret its entry names.
        if self.hosts.has_secrets(host, port) {
            return Err(refuse(format!(
                "host '{host}' port {port} needs a secret, and secrets are not sent yet"
            )));
        }
        let handle = self.manager.tcp_connect(host, port, timeout_ms).await?;
        let connection = Connection {
            transport,
            tls: false,
            refused: false,
        };
        self.connections.insert(handle, connection);
        Ok(handle)
    }

    async fn upgrade(
        &mut self,
        handle: u32,
        hostname: &str,
        timeout_ms: u32,
    ) -> Result<u32, TlsError> {
        let connection = self
            .connections
            .get_mut(&handle)
            .filter(|connection| !connection.tls)
            .ok_or(TlsError::InvalidHandle)?;
        if connection.refused {
            return Err(TlsError::Tcp(refuse(REFUSED_EARLIER)));
        }
        if connection.transport != Transport::Https {
            connection.refused = true;
            return Err(TlsError::Tcp(refuse("an HTTP port takes no TLS")));
        }
        // The engine gives up the TCP handle whether or not this works.
        let mut connection = self.connections.remove(&handle);
        let upgraded = self
            .manager
            .tls_upgrade(handle, hostname, timeout_ms)
            .await?;
        if let Some(connection) = connection.as_mut() {
            connection.tls = true;
        }
        self.connections
            .extend(connection.map(|connection| (upgraded, connection)));
        Ok(upgraded)
    }

    /// Whether plain text may pass on `handle`.
    fn plain_text(&mut self, handle: u32) -> Result<(), TcpError> {
        let connection = self
            .connections
            .get_mut(&handle)
            .filter(|connection| !connection.tls)
            .ok_or(TcpError::InvalidHandle)?;
        if connection.refused {
            return Err(refuse(REFUSED_EARLIER));
        }
        if connection.transport != Transport::Http {
            connection.refused = true;
            return Err(refuse("an HTTPS port takes no plain text"));
        }
        Ok(())
    }

    /// Whether TLS data may pass on `handle`.
    fn encrypted(&self, handle: u32) -> Result<(), TlsError> {
        match self.connections.get(&handle) {
            Some(connection) if connection.tls => Ok(()),
            _ => Err(TlsError::InvalidHandle),
        }
    }

    /// Forget `handle`, if it is an open one of the named kind.
    fn close(&mut self, handle: u32, tls: bool) -> bool {
        let open = self
            .connections
            .get(&handle)
            .is_some_and(|connection| connection.tls == tls);
        if open {
            self.connections.remove(&handle);
        }
        open
    }
}

const REFUSED_EARLIER: &str = "the connection was refused earlier";

fn refuse(why: impl Into<String>) -> TcpError {
    let why = why.into();
    debug!(%why, "refused a network request");
    TcpError::NotPermitted(why)
}
