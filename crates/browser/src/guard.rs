//! Decides where the browser may connect.
//!
//! The permission check sees only the URLs the model opens. Links, redirects
//! and scripts lead elsewhere, so a page could otherwise use the browser to
//! reach a router or an internal service and have the model read the answer.

use tokio::net::TcpStream;
use tokio::sync::watch;
use url::Url;

use assistant_core::net::{HostClass, classify_host, is_private, resolve_host};

/// A host and port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    host: String,
    port: u16,
}

impl Place {
    pub fn new(host: &str, port: u16) -> Self {
        let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
        Self { host, port }
    }

    fn of(url: &Url) -> Option<Self> {
        matches!(url.scheme(), "http" | "https").then_some(())?;
        Some(Self::new(url.host_str()?, url.port_or_known_default()?))
    }
}

/// Public hosts are always allowed. One private place is, from when the model
/// opens it until the tab leaves it.
pub(crate) struct Guard {
    private: watch::Sender<Option<Place>>,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            private: watch::channel(None).0,
        }
    }
}

impl Guard {
    /// Check `url`, which the model wants to open. If its host is private now,
    /// also returns the place to [`allow`](Self::allow) for it. A host that is
    /// public now must not turn private later.
    pub async fn open(&self, url: &str) -> Result<(Url, Option<Place>), String> {
        let url = Url::parse(url).map_err(|e| format!("Invalid URL '{url}': {e}"))?;
        let Some(place) = Place::of(&url) else {
            return Err(format!(
                "Only http and https URLs can be opened, not '{url}'"
            ));
        };
        let class = classify_host(&place.host, place.port).await;
        Ok((url, (class == HostClass::Private).then_some(place)))
    }

    /// Make `place` the only private one that is allowed.
    pub fn allow(&self, place: Option<Place>) {
        self.private.send_replace(place);
    }

    /// Whether the tab may go to `url` without the model having opened it.
    /// The error is for the model.
    pub async fn check_page(&self, url: &str) -> Result<(), String> {
        let refused = |why: &str| {
            Err(format!(
                "The page tried to load {url}, which was blocked: {why}. Use the open action if \
                 you need that address."
            ))
        };
        let Some(place) = Url::parse(url).ok().as_ref().and_then(Place::of) else {
            return refused("it is not a web address");
        };
        if self.allows(&place) {
            return Ok(());
        }
        match classify_host(&place.host, place.port).await {
            HostClass::Public => {
                self.allow(None);
                Ok(())
            }
            HostClass::Private => refused("it is on a private network"),
            HostClass::Unknown => refused("its host could not be resolved"),
        }
    }

    /// The tab now shows `url`, however it got there. Ends the exemption of any
    /// other place. Pages without a host say nothing about leaving.
    pub fn arrived(&self, url: &str) {
        let place = Url::parse(url).ok().as_ref().and_then(Place::of);
        if place.is_some_and(|place| !self.allows(&place)) {
            self.allow(None);
        }
    }

    /// Connect to `place` if the browser may. Connects to the very addresses
    /// that were checked, so a changed DNS answer cannot redirect it.
    pub async fn connect(&self, place: &Place) -> Option<Connection> {
        let addresses = resolve_host(&place.host, place.port).await?;
        let private = addresses.iter().any(|address| is_private(address.ip()));
        if private && !self.allows(place) {
            return None;
        }
        let stream = TcpStream::connect(&addresses[..]).await.ok()?;
        Some(Connection { stream, private })
    }

    /// Wait until the tab has left the private `place`.
    pub async fn left(&self, place: &Place) {
        let mut private = self.private.subscribe();
        let _ = private.wait_for(|p| p.as_ref() != Some(place)).await;
    }

    pub fn allows(&self, place: &Place) -> bool {
        self.private.borrow().as_ref() == Some(place)
    }
}

pub(crate) struct Connection {
    pub stream: TcpStream,
    pub private: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_opened_private_place_is_allowed_until_the_tab_leaves_it() {
        let guard = Guard::default();
        let (_, place) = guard.open("http://127.0.0.1:8080/start").await.unwrap();
        guard.allow(place);

        assert!(
            guard
                .check_page("http://127.0.0.1:8080/other")
                .await
                .is_ok()
        );
        for blocked in [
            "http://127.0.0.1:9090/",
            "http://2130706433/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
            "http://[::ffff:10.0.0.1]/",
        ] {
            let why = guard.check_page(blocked).await.unwrap_err();
            assert!(why.contains("private network"), "{blocked}: {why}");
        }
        let why = guard.check_page("file:///etc/passwd").await.unwrap_err();
        assert!(why.contains("not a web address"), "{why}");

        let place = Place::new("127.0.0.1", 8080);
        assert!(guard.allows(&place));
        assert!(guard.check_page("https://93.184.215.14/").await.is_ok());
        guard.left(&place).await;
        assert!(!guard.allows(&place));
        assert!(
            guard
                .check_page("http://127.0.0.1:8080/other")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_host_that_was_public_when_opened_gets_no_exemption() {
        let guard = Guard::default();
        let (_, place) = guard.open("http://93.184.215.14/").await.unwrap();
        assert_eq!(place, None);
    }

    #[tokio::test]
    async fn showing_another_page_ends_the_exemption() {
        let guard = Guard::default();
        let place = Place::new("127.0.0.1", 8080);
        guard.allow(Some(place.clone()));
        guard.arrived("about:blank");
        guard.arrived("http://127.0.0.1:8080/other");
        assert!(guard.allows(&place));
        guard.arrived("http://192.168.1.1/");
        assert!(!guard.allows(&place));
    }

    #[tokio::test]
    async fn opens_only_web_addresses() {
        let guard = Guard::default();
        for url in [
            "file:///etc/passwd",
            "chrome://settings",
            "javascript:alert(1)",
            "data:text/html,x",
            "example.com",
        ] {
            assert!(guard.open(url).await.is_err(), "{url}");
        }
    }
}
