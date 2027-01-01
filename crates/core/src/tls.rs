//! Process-wide TLS crypto provider setup.
//!
//! The workspace compiles a single rustls backend, `aws-lc-rs`. HTTP clients
//! are built with reqwest's `rustls-no-provider` feature, which leaves provider
//! selection to the process, so every binary calls [`install_crypto_provider`]
//! before it opens its first TLS connection.

/// Installs `aws-lc-rs` as the process-wide default rustls crypto provider.
///
/// Safe to call repeatedly and from several threads. If another provider is
/// already installed, it stays in place.
pub fn install_crypto_provider() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

/// Installs the provider before test binaries start, so tests that build a
/// reqwest client need no setup. Enabled through the `test-tls` feature.
#[cfg(feature = "test-tls")]
#[ctor::ctor(unsafe)]
fn install_crypto_provider_for_tests() {
    install_crypto_provider();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reqwest_client_builds_after_install_crypto_provider() {
        install_crypto_provider();
        reqwest::Client::builder()
            .build()
            .expect("reqwest client should build once the crypto provider is installed");
    }

    #[test]
    fn install_is_idempotent_and_sets_the_default_provider() {
        install_crypto_provider();
        install_crypto_provider();
        assert!(
            rustls::crypto::CryptoProvider::get_default().is_some(),
            "a default crypto provider should be installed"
        );
    }

    #[test]
    fn default_provider_offers_post_quantum_key_exchange() {
        install_crypto_provider();
        let provider = rustls::crypto::CryptoProvider::get_default()
            .expect("a default crypto provider should be installed");
        assert!(
            provider
                .kx_groups
                .iter()
                .any(|group| group.name() == rustls::NamedGroup::X25519MLKEM768),
            "the provider should offer X25519MLKEM768"
        );
    }
}
