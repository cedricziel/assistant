//! A SOCKS5 proxy on loopback that every connection of one browser goes
//! through, so that [`Guard`] sees them all, whatever started them.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;
use tracing::debug;

use crate::guard::{Guard, Place};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

const VERSION: u8 = 5;
const CONNECT: u8 = 1;
const GRANTED: u8 = 0;
const REFUSED: u8 = 2;

/// Runs until dropped, and its connections with it.
pub(crate) struct Proxy {
    address: SocketAddr,
    task: JoinHandle<()>,
}

impl Proxy {
    pub async fn start(guard: Arc<Guard>) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .context("Could not start the browser's proxy")?;
        let address = listener.local_addr()?;
        let task = tokio::spawn(async move {
            let mut tunnels = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => match accepted {
                        Ok((client, _)) => {
                            let guard = guard.clone();
                            tunnels.spawn(async move {
                                if let Err(e) = serve(client, &guard).await {
                                    debug!(error = %e, "browser connection failed");
                                }
                            });
                        }
                        // Out of file descriptors, say.
                        Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                    },
                    Some(_) = tunnels.join_next() => {}
                }
            }
        });
        Ok(Self { address, task })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(mut client: TcpStream, guard: &Guard) -> Result<()> {
    let place = timeout(HANDSHAKE_TIMEOUT, handshake(&mut client)).await??;
    let connection = timeout(CONNECT_TIMEOUT, guard.connect(&place))
        .await
        .ok()
        .flatten();
    let status = if connection.is_some() {
        GRANTED
    } else {
        REFUSED
    };
    // The bound address, which clients ignore.
    client
        .write_all(&[VERSION, status, 0, 1, 0, 0, 0, 0, 0, 0])
        .await?;
    let Some(mut connection) = connection else {
        return Ok(());
    };
    let copied = copy_bidirectional(&mut client, &mut connection.stream);
    if connection.private {
        // The browser would reuse the connection for the next page.
        tokio::select! {
            copied = copied => copied?,
            () = guard.left(&place) => return Ok(()),
        };
    } else {
        copied.await?;
    }
    Ok(())
}

/// Read where the client wants to go.
async fn handshake(client: &mut TcpStream) -> Result<Place> {
    if client.read_u8().await? != VERSION {
        bail!("not SOCKS5");
    }
    let mut methods = vec![0; client.read_u8().await?.into()];
    client.read_exact(&mut methods).await?;
    // No authentication.
    client.write_all(&[VERSION, 0]).await?;

    let mut request = [0; 4];
    client.read_exact(&mut request).await?;
    let [VERSION, CONNECT, _, kind] = request else {
        bail!("not a connect request");
    };
    let host = match kind {
        1 => Ipv4Addr::from(client.read_u32().await?).to_string(),
        3 => {
            let mut name = vec![0; client.read_u8().await?.into()];
            client.read_exact(&mut name).await?;
            String::from_utf8(name)?
        }
        4 => Ipv6Addr::from(client.read_u128().await?).to_string(),
        _ => bail!("unknown address type"),
    };
    Ok(Place::new(&host, client.read_u16().await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection through `proxy` to `host`, and the answer to the request.
    async fn through(proxy: &Proxy, host: &str, port: u16) -> (TcpStream, u8) {
        let mut stream = TcpStream::connect(proxy.address()).await.unwrap();
        let mut hello = vec![VERSION, 1, 0, VERSION, CONNECT, 0, 3, host.len() as u8];
        hello.extend(host.as_bytes());
        hello.extend(port.to_be_bytes());
        stream.write_all(&hello).await.unwrap();
        let mut answer = [0; 12];
        stream.read_exact(&mut answer).await.unwrap();
        (stream, answer[3])
    }

    #[tokio::test]
    async fn a_private_connection_ends_when_the_tab_leaves() {
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = target.local_addr().unwrap().port();
        let guard = Arc::new(Guard::default());
        let proxy = Proxy::start(guard.clone()).await.unwrap();

        for host in ["127.0.0.1", "localhost", "::1", "nowhere.invalid"] {
            let (_, status) = through(&proxy, host, port).await;
            assert_eq!(status, REFUSED, "{host}");
        }

        let (_, private) = guard
            .open(&format!("http://127.0.0.1:{port}"))
            .await
            .unwrap();
        guard.allow(private);
        let (mut client, status) = through(&proxy, "127.0.0.1", port).await;
        assert_eq!(status, GRANTED);
        let (mut server, _) = target.accept().await.unwrap();
        client.write_all(b"ping").await.unwrap();
        let mut got = [0; 4];
        server.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"ping");

        guard.check_page("https://93.184.215.14/").await.unwrap();
        let ended = timeout(Duration::from_secs(5), client.read(&mut got)).await;
        assert!(matches!(ended, Ok(Ok(0) | Err(_))), "{ended:?}");
        let (_, status) = through(&proxy, "127.0.0.1", port).await;
        assert_eq!(status, REFUSED);
    }
}
