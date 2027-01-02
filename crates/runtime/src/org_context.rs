//! The settings and LLM client of one organization.
//!
//! Each org carries its own `org.toml`, so a space gets its LLM provider and
//! feature settings from the org it belongs to. [`OrgContexts`] loads them on
//! first use and caches them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result};

use assistant_core::types::agent::OrgConfig;
use assistant_core::types::llm::{
    EmbeddingConfig, EmbeddingProviderKind, LlmConfig, OPENROUTER_API_KEY_ENV,
    resolve_openrouter_key,
};
use assistant_core::{
    EmbeddingProvider, LlmEmbedder, LlmProvider, Secret, WithEmbeddingOverride, load_org_config,
};
use assistant_llm_provider::{
    OllamaConfig, OllamaProvider, OpenAIProvider, OpenAIProviderConfig, OpenRouterEmbedder,
    VoyageConfig, VoyageEmbedder,
};

/// Adjusts a freshly loaded [`OrgConfig`], e.g. to apply command-line overrides.
pub type OrgConfigAdjust = Arc<dyn Fn(&mut OrgConfig) -> Result<()> + Send + Sync>;

/// An org's settings together with the LLM client built from them.
#[derive(Clone)]
pub struct OrgContext {
    pub config: Arc<OrgConfig>,
    pub llm: Arc<dyn LlmProvider>,
}

enum Source {
    /// Read `orgs/{slug}/org.toml` under `base_dir`.
    Files {
        base_dir: PathBuf,
        adjust: Option<OrgConfigAdjust>,
    },
    /// Serve one context to every org.
    Fixed(OrgContext),
}

/// Resolves an org slug to its [`OrgContext`], built once per org.
pub struct OrgContexts {
    source: Source,
    cache: Mutex<HashMap<String, OrgContext>>,
}

impl OrgContexts {
    /// Read each org's `org.toml` from the install root `base_dir`.
    pub fn from_files(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            source: Source::Files {
                base_dir: base_dir.into(),
                adjust: None,
            },
            cache: Mutex::default(),
        }
    }

    /// Run `adjust` on every org config right after it is loaded.
    pub fn with_adjust(mut self, adjust: OrgConfigAdjust) -> Self {
        if let Source::Files { adjust: slot, .. } = &mut self.source {
            *slot = Some(adjust);
        }
        self
    }

    /// Give every org `config` and `llm`, without touching the filesystem.
    pub fn fixed(config: OrgConfig, llm: Arc<dyn LlmProvider>) -> Self {
        Self {
            source: Source::Fixed(OrgContext {
                config: Arc::new(config),
                llm,
            }),
            cache: Mutex::default(),
        }
    }

    /// The context of `org_slug`, loaded on first use.
    pub fn get(&self, org_slug: &str) -> Result<OrgContext> {
        let (base_dir, adjust) = match &self.source {
            Source::Fixed(ctx) => return Ok(ctx.clone()),
            Source::Files { base_dir, adjust } => (base_dir, adjust),
        };
        if let Some(ctx) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(org_slug)
        {
            return Ok(ctx.clone());
        }
        let mut config = load_org_config(base_dir, org_slug)?;
        if let Some(adjust) = adjust {
            adjust(&mut config).with_context(|| format!("adjusting config of org {org_slug}"))?;
        }
        let llm = build_llm(&config.llm)
            .with_context(|| format!("building the LLM client of org {org_slug}"))?;
        let ctx = OrgContext {
            config: Arc::new(config),
            llm,
        };
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(org_slug.to_owned(), ctx.clone());
        Ok(ctx)
    }

    /// Forget an org's cached context so the next [`get`](Self::get) rereads its file.
    pub fn evict(&self, org_slug: &str) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(org_slug);
    }
}

/// The configured chat provider, wrapped with the dedicated embedding provider
/// when `[llm.embeddings]` is set.
pub fn build_llm(cfg: &LlmConfig) -> Result<Arc<dyn LlmProvider>> {
    let llm =
        assistant_llm_provider::create_provider(cfg).context("Failed to create LLM provider")?;
    let Some(emb_cfg) = &cfg.embeddings else {
        return Ok(llm);
    };
    let embedder = build_embedding_provider(emb_cfg, cfg)
        .context("Failed to build dedicated embedding provider")?;
    tracing::info!(
        provider = ?emb_cfg.provider,
        model = emb_cfg.model.as_deref().unwrap_or("(default)"),
        "Using dedicated embedding provider"
    );
    Ok(Arc::new(WithEmbeddingOverride::new(llm, embedder)))
}

/// Build a dedicated [`EmbeddingProvider`] from an [`EmbeddingConfig`].
///
/// Falls back to provider-specific env vars for API keys.
fn build_embedding_provider(
    emb_cfg: &EmbeddingConfig,
    main_cfg: &LlmConfig,
) -> Result<Arc<dyn EmbeddingProvider>> {
    match emb_cfg.provider {
        EmbeddingProviderKind::Ollama => {
            let ollama_cfg = OllamaConfig {
                model: "unused".to_string(),
                base_url: emb_cfg
                    .base_url
                    .clone()
                    .unwrap_or_else(|| main_cfg.base_url.clone()),
                timeout_secs: main_cfg.timeout_secs,
                embedding_model: emb_cfg.model.clone().unwrap_or_else(|| {
                    assistant_llm_provider::ollama::DEFAULT_EMBEDDING_MODEL.to_string()
                }),
            };
            let provider = OllamaProvider::new(ollama_cfg)
                .context("Failed to create Ollama embedding provider")?;
            Ok(Arc::new(LlmEmbedder(Arc::new(provider))))
        }
        EmbeddingProviderKind::OpenAI => {
            let api_key = emb_cfg
                .api_key
                .clone()
                .or_else(|| std::env::var("OPENAI_API_KEY").ok().map(Secret::from))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "OpenAI embedding provider requires an API key. \
                         Set api_key in [llm.embeddings] or OPENAI_API_KEY env var."
                    )
                })?;
            let provider_cfg = OpenAIProviderConfig {
                model: "unused".to_string(),
                base_url: emb_cfg
                    .base_url
                    .clone()
                    .unwrap_or_else(|| "https://api.openai.com/v1".to_string()),
                timeout_secs: main_cfg.timeout_secs,
                max_tokens: 8192,
                embedding_model: emb_cfg.model.clone().unwrap_or_else(|| {
                    assistant_llm_provider::openai::DEFAULT_EMBEDDING_MODEL.to_string()
                }),
                web_search: None,
            };
            let provider = OpenAIProvider::new(provider_cfg, api_key.expose())
                .context("Failed to create OpenAI embedding provider")?;
            Ok(Arc::new(LlmEmbedder(Arc::new(provider))))
        }
        EmbeddingProviderKind::OpenRouter => {
            let api_key = resolve_openrouter_key(
                emb_cfg.api_key.as_ref(),
                main_cfg,
                OPENROUTER_API_KEY_ENV,
                |name| std::env::var(name).ok(),
            )
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "OpenRouter embedding provider requires an API key. Set api_key in \
                     [llm.embeddings] or [llm], or the OPENROUTER_API_KEY env var."
                )
            })?;
            let embedder = OpenRouterEmbedder::new(
                emb_cfg.base_url.clone().unwrap_or_else(|| {
                    assistant_llm_provider::openrouter::DEFAULT_BASE_URL.to_string()
                }),
                api_key,
                main_cfg.timeout_secs,
                emb_cfg.model.clone().unwrap_or_else(|| {
                    assistant_llm_provider::openrouter::DEFAULT_EMBEDDING_MODEL.to_string()
                }),
                emb_cfg.openrouter.provider.clone(),
            )
            .context("Failed to create OpenRouter embedding provider")?;
            Ok(Arc::new(embedder))
        }
        EmbeddingProviderKind::Voyage => {
            let api_key = emb_cfg
                .api_key
                .clone()
                .or_else(|| std::env::var("VOYAGE_API_KEY").ok().map(Secret::from))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "Voyage AI embedding provider requires an API key. \
                         Set api_key in [llm.embeddings] or VOYAGE_API_KEY env var."
                    )
                })?;
            let mut voyage_cfg = VoyageConfig::new(api_key);
            if let Some(ref url) = emb_cfg.base_url {
                voyage_cfg = voyage_cfg.with_base_url(url.clone());
            }
            if let Some(ref model) = emb_cfg.model {
                voyage_cfg = voyage_cfg.with_model(model.clone());
            }
            let embedder = VoyageEmbedder::new(voyage_cfg)
                .context("Failed to create Voyage AI embedding provider")?;
            Ok(Arc::new(embedder))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{body_partial_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use assistant_core::org_config_path;
    use assistant_core::types::llm::LlmConfig;
    use assistant_llm_provider::ollama::DEFAULT_EMBEDDING_MODEL;

    use super::*;

    fn write_org(base: &std::path::Path, slug: &str, content: &str) {
        let path = org_config_path(base, slug).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn each_org_gets_the_llm_of_its_own_org_toml() {
        let tmp = tempfile::tempdir().unwrap();
        write_org(
            tmp.path(),
            "acme",
            "[llm]\nprovider = \"ollama\"\nmodel = \"acme-model\"\n",
        );
        write_org(
            tmp.path(),
            "globex",
            "[llm]\nprovider = \"ollama\"\nmodel = \"globex-model\"\n",
        );
        let orgs = OrgContexts::from_files(tmp.path());

        let acme = orgs.get("acme").unwrap();
        let globex = orgs.get("globex").unwrap();
        assert_eq!(acme.llm.model_name(), "acme-model");
        assert_eq!(globex.llm.model_name(), "globex-model");
        assert_eq!(acme.config.llm.model, "acme-model");
    }

    #[test]
    fn an_org_is_loaded_once_until_evicted() {
        let tmp = tempfile::tempdir().unwrap();
        write_org(tmp.path(), "acme", "[llm]\nmodel = \"first\"\n");
        let orgs = OrgContexts::from_files(tmp.path());
        let first = orgs.get("acme").unwrap();
        assert!(Arc::ptr_eq(
            &first.config,
            &orgs.get("acme").unwrap().config
        ));

        write_org(tmp.path(), "acme", "[llm]\nmodel = \"second\"\n");
        assert_eq!(orgs.get("acme").unwrap().llm.model_name(), "first");
        orgs.evict("acme");
        assert_eq!(orgs.get("acme").unwrap().llm.model_name(), "second");
    }

    #[test]
    fn adjust_runs_on_every_loaded_org() {
        let tmp = tempfile::tempdir().unwrap();
        write_org(tmp.path(), "acme", "[llm]\nmodel = \"from-file\"\n");
        let orgs = OrgContexts::from_files(tmp.path()).with_adjust(Arc::new(|config| {
            config.llm.model = "from-flag".to_string();
            Ok(())
        }));
        assert_eq!(orgs.get("acme").unwrap().llm.model_name(), "from-flag");
        assert_eq!(orgs.get("other").unwrap().llm.model_name(), "from-flag");
    }

    #[test]
    fn a_malformed_org_toml_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        write_org(tmp.path(), "acme", "{{{{");
        assert!(OrgContexts::from_files(tmp.path()).get("acme").is_err());
    }

    #[test]
    fn a_traversal_slug_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(OrgContexts::from_files(tmp.path()).get("../x").is_err());
    }

    #[test]
    fn fixed_serves_the_same_context_to_every_org() {
        let llm: Arc<dyn LlmProvider> =
            Arc::new(assistant_llm_provider::scripted::ScriptedLlmProvider::new());
        let orgs = OrgContexts::fixed(OrgConfig::default(), llm);
        assert!(Arc::ptr_eq(
            &orgs.get("a").unwrap().config,
            &orgs.get("b").unwrap().config
        ));
    }

    /// Answer embedding requests that name `model` with `[0.5]`.
    async fn mount_ollama_embeddings(server: &MockServer, model: &str) {
        Mock::given(method("POST"))
            .and(path("/api/embed"))
            .and(body_partial_json(json!({"model": model})))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"embeddings": [[0.5]]})))
            .mount(server)
            .await;
    }

    fn base_llm_cfg() -> LlmConfig {
        LlmConfig {
            base_url: "http://localhost:11434".to_string(),
            ..LlmConfig::default()
        }
    }

    mod openrouter_embeddings {
        use serde_json::{Value, json};
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        use assistant_core::Secret;
        use assistant_core::types::llm::{
            EmbeddingConfig, EmbeddingOpenRouterOptions, EmbeddingProviderKind, LlmConfig,
            LlmProviderKind, OpenRouterDataCollection, OpenRouterRouting,
        };

        use super::super::build_embedding_provider;

        fn openrouter_embeddings(base_url: &str, api_key: Option<&str>) -> EmbeddingConfig {
            EmbeddingConfig {
                provider: EmbeddingProviderKind::OpenRouter,
                model: None,
                base_url: Some(base_url.to_string()),
                api_key: api_key.map(Secret::new),
                openrouter: EmbeddingOpenRouterOptions {
                    provider: Some(OpenRouterRouting {
                        data_collection: Some(OpenRouterDataCollection::Deny),
                        ..OpenRouterRouting::default()
                    }),
                },
            }
        }

        #[tokio::test]
        async fn reuses_the_chat_key_and_sends_default_model_and_routing() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/embeddings"))
                .and(header("authorization", "Bearer sk-or-chat"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
                    {"index": 0, "embedding": [0.5]}
                ]})))
                .expect(1)
                .mount(&server)
                .await;
            let main = LlmConfig {
                provider: LlmProviderKind::OpenRouter,
                api_key: Some(Secret::new("sk-or-chat")),
                ..LlmConfig::default()
            };

            let embedder =
                build_embedding_provider(&openrouter_embeddings(&server.uri(), None), &main)
                    .unwrap();
            assert_eq!(embedder.embed("hi").await.unwrap(), [0.5]);

            let requests = server.received_requests().await.unwrap();
            let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
            assert_eq!(body["model"], "openai/text-embedding-3-small");
            assert_eq!(body["provider"], json!({"data_collection": "deny"}));
        }

        #[test]
        fn fails_without_any_openrouter_key() {
            // SAFETY: test-only env mutation.
            let prev = std::env::var("OPENROUTER_API_KEY").ok();
            unsafe { std::env::remove_var("OPENROUTER_API_KEY") };
            let main = LlmConfig {
                provider: LlmProviderKind::Anthropic,
                ..LlmConfig::default()
            };
            let err =
                build_embedding_provider(&openrouter_embeddings("http://unused", None), &main)
                    .err()
                    .expect("must error");
            assert!(err.to_string().contains("OpenRouter"), "{err}");
            if let Some(v) = prev {
                unsafe { std::env::set_var("OPENROUTER_API_KEY", v) };
            }
        }

        #[tokio::test]
        async fn its_own_key_wins_over_the_chat_key() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/embeddings"))
                .and(header("authorization", "Bearer sk-or-emb"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
                    {"index": 0, "embedding": [0.5]}
                ]})))
                .mount(&server)
                .await;
            for provider in [LlmProviderKind::Anthropic, LlmProviderKind::OpenRouter] {
                let main = LlmConfig {
                    provider,
                    api_key: Some(Secret::new("sk-chat")),
                    ..LlmConfig::default()
                };
                let embedder = build_embedding_provider(
                    &openrouter_embeddings(&server.uri(), Some("sk-or-emb")),
                    &main,
                )
                .unwrap();
                assert_eq!(embedder.embed("hi").await.unwrap(), [0.5]);
            }
        }
    }

    #[tokio::test]
    async fn ollama_embeddings_default_to_the_chat_server_and_the_default_model() {
        let server = MockServer::start().await;
        mount_ollama_embeddings(&server, DEFAULT_EMBEDDING_MODEL).await;
        let emb = EmbeddingConfig {
            provider: EmbeddingProviderKind::Ollama,
            model: None,
            base_url: None,
            api_key: None,
            openrouter: Default::default(),
        };
        let main = LlmConfig {
            base_url: server.uri(),
            ..LlmConfig::default()
        };

        let embedder = build_embedding_provider(&emb, &main).unwrap();
        assert_eq!(embedder.embed("hi").await.unwrap(), [0.5]);
    }

    #[tokio::test]
    async fn ollama_embeddings_use_their_own_server_and_model() {
        let server = MockServer::start().await;
        mount_ollama_embeddings(&server, "my-embedder").await;
        let emb = EmbeddingConfig {
            provider: EmbeddingProviderKind::Ollama,
            model: Some("my-embedder".to_string()),
            base_url: Some(server.uri()),
            api_key: None,
            openrouter: Default::default(),
        };

        let embedder = build_embedding_provider(&emb, &base_llm_cfg()).unwrap();
        assert_eq!(embedder.embed("hi").await.unwrap(), [0.5]);
    }

    #[test]
    fn openai_embedding_provider_errors_without_key() {
        let emb = EmbeddingConfig {
            provider: EmbeddingProviderKind::OpenAI,
            model: None,
            base_url: None,
            api_key: None,
            openrouter: Default::default(),
        };
        let main = base_llm_cfg();
        // Make sure the env var isn't bleeding in from the host shell.
        // SAFETY: test-only env mutation.
        let prev = std::env::var("OPENAI_API_KEY").ok();
        unsafe {
            std::env::remove_var("OPENAI_API_KEY");
        }
        let err = build_embedding_provider(&emb, &main)
            .err()
            .expect("must error");
        assert!(err.to_string().contains("OpenAI"));
        if let Some(v) = prev {
            unsafe {
                std::env::set_var("OPENAI_API_KEY", v);
            }
        }
    }

    #[tokio::test]
    async fn openai_embeddings_use_their_own_key_server_and_model() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/embeddings"))
            .and(header("authorization", "Bearer sk-emb"))
            .and(body_partial_json(json!({"model": "my-embedder"})))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "object": "list",
                "model": "my-embedder",
                "data": [{"object": "embedding", "index": 0, "embedding": [0.5]}],
                "usage": {"prompt_tokens": 1, "total_tokens": 1}
            })))
            .mount(&server)
            .await;
        let emb = EmbeddingConfig {
            provider: EmbeddingProviderKind::OpenAI,
            model: Some("my-embedder".to_string()),
            base_url: Some(server.uri()),
            api_key: Some("sk-emb".into()),
            openrouter: Default::default(),
        };

        let embedder = build_embedding_provider(&emb, &base_llm_cfg()).unwrap();
        assert_eq!(embedder.embed("hi").await.unwrap(), [0.5]);
    }

    #[test]
    fn voyage_embedding_provider_errors_without_key() {
        let emb = EmbeddingConfig {
            provider: EmbeddingProviderKind::Voyage,
            model: None,
            base_url: None,
            api_key: None,
            openrouter: Default::default(),
        };
        let main = base_llm_cfg();
        // SAFETY: test-only.
        let prev = std::env::var("VOYAGE_API_KEY").ok();
        unsafe {
            std::env::remove_var("VOYAGE_API_KEY");
        }
        let err = build_embedding_provider(&emb, &main)
            .err()
            .expect("must error");
        assert!(err.to_string().contains("VOYAGE_API_KEY"), "{err}");
        if let Some(v) = prev {
            unsafe {
                std::env::set_var("VOYAGE_API_KEY", v);
            }
        }
    }

    #[tokio::test]
    async fn voyage_embeddings_use_their_own_key_server_and_model() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/embeddings"))
            .and(header("authorization", "Bearer voyage-key"))
            .and(body_partial_json(json!({"model": "voyage-large-2"})))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "model": "voyage-large-2",
                "data": [{"index": 0, "embedding": [0.5]}],
                "usage": {"total_tokens": 1}
            })))
            .mount(&server)
            .await;
        let emb = EmbeddingConfig {
            provider: EmbeddingProviderKind::Voyage,
            model: Some("voyage-large-2".to_string()),
            base_url: Some(server.uri()),
            api_key: Some("voyage-key".into()),
            openrouter: Default::default(),
        };

        let embedder = build_embedding_provider(&emb, &base_llm_cfg()).unwrap();
        assert_eq!(embedder.embed("hi").await.unwrap(), [0.5]);
    }
}
