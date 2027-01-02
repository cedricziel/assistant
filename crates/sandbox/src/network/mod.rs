//! Network access for one run: the hosts the organization lists, and nothing
//! else.

mod address;
mod handler;
mod hosts;
mod resolver;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::Result;
use assistant_core::types::sandbox_network::SandboxNetworkConfig;
use eryx::{ConnectionManager, HttpRule, NetConfig, NetRequest};
use tokio::sync::mpsc;

use self::handler::Handler;
use self::hosts::Hosts;
use self::resolver::{Filtered, SystemResolver};
use crate::drive::HostWork;

pub use resolver::NameResolver;

/// What the network of a run takes from the machine it runs on.
#[derive(Debug, Clone, Default)]
pub struct NetworkEnvironment {
    /// `None` is the system's resolver.
    pub resolver: Option<Arc<dyn NameResolver>>,
    /// DER certificates of authorities trusted besides the public ones.
    pub root_certificates: Vec<Vec<u8>>,
}

/// Serve the network requests of one run that may reach the hosts of `config`.
pub(crate) fn serve(
    config: Arc<SandboxNetworkConfig>,
    environment: &NetworkEnvironment,
    requests: mpsc::Receiver<NetRequest>,
) -> Result<HostWork> {
    let hosts = Hosts(config);
    // No secrets yet: a script sends what it has, which is none of theirs.
    let manager = ConnectionManager::new(policy(&hosts, environment), Default::default())
        .map_err(anyhow::Error::msg)?;
    let busy = Arc::new(AtomicBool::new(false));
    Ok(HostWork {
        serve: Box::pin(Handler::new(hosts, manager).serve(requests, busy.clone())),
        busy,
    })
}

/// The engine's policy for `hosts`: each port of each entry, and on each an
/// HTTP rule, without which the engine passes any bytes and any `Host`.
fn policy(hosts: &Hosts, environment: &NetworkEnvironment) -> NetConfig {
    let names = environment
        .resolver
        .clone()
        .unwrap_or_else(|| Arc::new(SystemResolver));
    let mut policy = NetConfig::default()
        // The default patterns would refuse a private address by its
        // spelling. The list of hosts and the resolver decide.
        .with_blocked_hosts(Vec::<String>::new())
        .with_resolver(Filtered {
            hosts: hosts.clone(),
            names,
        });
    for entry in &hosts.0.hosts {
        for port in entry.https_ports.iter().chain(&entry.http_ports) {
            let pattern = hosts::pattern(&entry.host, *port);
            let mut rule = HttpRule::new(&pattern);
            if let Some(methods) = &entry.methods {
                rule = rule.with_methods(methods);
            }
            if let Some(paths) = &entry.paths {
                rule = rule.with_paths(paths);
            }
            policy = policy.allow_host(&pattern).allow_http(rule);
            if entry.private {
                policy = policy.allow_internal_host(pattern);
            }
        }
    }
    for certificate in &environment.root_certificates {
        policy = policy.with_root_cert(certificate.clone());
    }
    policy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::hosts::tests::hosts;

    /// The engine refuses a policy it cannot enforce, which would fail every
    /// run of the organization, so what loads must pass it.
    #[test]
    fn the_engine_takes_every_kind_of_entry_the_configuration_does() {
        let hosts = hosts(
            r#"
[[network.hosts]]
host = "my_host.lan"
private = true
https_ports = [443, 8443]
http_ports = [80]
methods = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"]
paths = ["/", "/a/", "/api/v1.0/x_y-z~", "/a:b@c;d=1,e&f+g!$'()"]

[[network.hosts]]
host = "*.example.test"

[[network.hosts]]
host = "0:0:0:0:0:0:0:1"

[[network.hosts]]
host = "::ffff:10.0.0.1"
"#,
        );

        let policy = policy(&hosts, &NetworkEnvironment::default());

        assert_eq!(policy.validate(), Ok(()));
        assert!(policy.allowed_hosts().contains(&"[::1]:443".to_string()));
        assert!(policy.allowed_hosts().contains(&"10.0.0.1:443".to_string()));
    }
}
