//! Looks names up and drops the addresses a host may not have.

use std::fmt::Debug;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;

use super::address::{Reach, reach};
use super::hosts::Hosts;

/// Looks up the addresses of a host name or address literal.
#[async_trait]
pub trait NameResolver: Debug + Send + Sync {
    async fn resolve(&self, host: &str, port: u16) -> io::Result<Vec<SocketAddr>>;
}

#[derive(Debug)]
pub(super) struct SystemResolver;

#[async_trait]
impl NameResolver for SystemResolver {
    async fn resolve(&self, host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        Ok(tokio::net::lookup_host((host, port)).await?.collect())
    }
}

/// The only resolver the engine gets, so what it drops is never dialled.
#[derive(Debug)]
pub(super) struct Filtered {
    pub(super) hosts: Hosts,
    pub(super) names: Arc<dyn NameResolver>,
}

#[async_trait]
impl eryx::Resolver for Filtered {
    async fn resolve(&self, host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        let open = match self.hosts.private(host, port) {
            true => Reach::Private,
            false => Reach::Public,
        };
        let mut addresses = self.names.resolve(host, port).await?;
        let answered = !addresses.is_empty();
        addresses.retain(|address| reach(address.ip()) <= open);
        // The script must not learn where the name points.
        if answered && addresses.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("host '{host}' resolves to no address it may have"),
            ));
        }
        Ok(addresses)
    }
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;

    use eryx::Resolver as _;

    use super::*;
    use crate::network::hosts::tests::hosts;

    #[derive(Debug)]
    struct Answers(Vec<&'static str>);

    #[async_trait]
    impl NameResolver for Answers {
        async fn resolve(&self, _: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
            Ok(self
                .0
                .iter()
                .map(|ip| SocketAddr::new(ip.parse::<IpAddr>().expect("an address"), port))
                .collect())
        }
    }

    async fn resolve(entry: &str, answers: &[&'static str]) -> io::Result<Vec<String>> {
        let filtered = Filtered {
            hosts: hosts(&format!(
                "[[network.hosts]]\nhost = \"a.example.test\"\n{entry}"
            )),
            names: Arc::new(Answers(answers.to_vec())),
        };
        let addresses = filtered.resolve("a.example.test", 443).await?;
        Ok(addresses.iter().map(|a| a.ip().to_string()).collect())
    }

    const MIXED: [&str; 4] = ["93.184.215.14", "10.0.0.1", "169.254.169.254", "fe80::1"];

    #[tokio::test]
    async fn only_the_refused_addresses_drop_out_of_an_answer() {
        assert_eq!(resolve("", &MIXED).await.unwrap(), ["93.184.215.14"]);
        assert_eq!(
            resolve("private = true", &MIXED).await.unwrap(),
            ["93.184.215.14", "10.0.0.1"]
        );
    }

    #[tokio::test]
    async fn an_answer_with_nothing_left_is_an_error_that_names_no_address() {
        for (entry, answers) in [
            ("", vec!["10.0.0.1"]),
            ("private = true", vec!["169.254.169.254", "fd00:ec2::254"]),
        ] {
            let error = resolve(entry, &answers).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{entry}");
            for address in answers {
                assert!(!error.to_string().contains(address), "{error}");
            }
        }
    }
}
