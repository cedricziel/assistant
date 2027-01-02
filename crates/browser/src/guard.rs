//! Decides which pages the browser may load.
//!
//! The permission check sees only the URLs the model opens. Links, redirects
//! and scripts lead elsewhere, so a page could otherwise send the browser to a
//! router or an internal service and have the model read the answer.

use std::collections::HashSet;
use std::sync::Mutex;

use url::Url;

use assistant_core::net::{HostClass, classify_host};

use crate::cdp::lock;

/// Origins the model opened itself.
#[derive(Default)]
pub(crate) struct Guard {
    opened: Mutex<HashSet<String>>,
}

impl Guard {
    /// Accept `url` as one the model may open, and its origin from now on.
    pub fn open(&self, url: &str) -> Result<Url, String> {
        let url = Url::parse(url).map_err(|e| format!("Invalid URL '{url}': {e}"))?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(format!(
                "Only http and https URLs can be opened, not '{url}'"
            ));
        }
        lock(&self.opened).insert(url.origin().ascii_serialization());
        Ok(url)
    }

    /// Whether a page may load `url` without the model having opened it.
    /// The error is for the model.
    pub async fn check(&self, url: &str) -> Result<(), String> {
        let refused = |why: &str| {
            Err(format!(
                "The page tried to load {url}, which was blocked: {why}. Use the open action if \
                 you need that address."
            ))
        };
        let Ok(parsed) = Url::parse(url) else {
            return refused("the address is not valid");
        };
        if lock(&self.opened).contains(&parsed.origin().ascii_serialization()) {
            return Ok(());
        }
        let (true, Some(host)) = (
            matches!(parsed.scheme(), "http" | "https"),
            parsed.host_str(),
        ) else {
            return refused("it is not a web address");
        };
        match classify_host(host, parsed.port_or_known_default().unwrap_or(443)).await {
            HostClass::Public => Ok(()),
            HostClass::Private => refused("it is on a private network"),
            HostClass::Unknown => refused("its host could not be resolved"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_opened_origins_may_be_private() {
        let guard = Guard::default();
        guard.open("http://127.0.0.1:8080/start").unwrap();

        assert!(guard.check("http://127.0.0.1:8080/other").await.is_ok());
        assert!(guard.check("https://93.184.215.14/").await.is_ok());
        for blocked in [
            "http://127.0.0.1:9090/",
            "https://127.0.0.1:8080/",
            "http://2130706433/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
            "http://[::ffff:10.0.0.1]/",
        ] {
            let why = guard.check(blocked).await.unwrap_err();
            assert!(why.contains("private network"), "{blocked}: {why}");
        }
        let why = guard.check("file:///etc/passwd").await.unwrap_err();
        assert!(why.contains("not a web address"), "{why}");
    }

    #[test]
    fn opens_only_web_addresses() {
        let guard = Guard::default();
        for url in [
            "file:///etc/passwd",
            "chrome://settings",
            "javascript:alert(1)",
            "data:text/html,x",
            "example.com",
        ] {
            assert!(guard.open(url).is_err(), "{url}");
        }
    }
}
