//! Per-space runtimes.
//!
//! A [`SpaceRuntime`] is everything a turn needs, bound to one space's
//! database: the skill registry, tool executor, message bus and orchestrator.
//! [`SpaceRuntimes`] builds them lazily per `(org, space)` and caches them, so
//! a turn submitted for space B reads and writes B's `space.db` and never
//! touches another space.
//!
//! A space gets its LLM provider and settings from the org it belongs to
//! ([`OrgContexts`]); the confirmation callback and MCP tools are shared by
//! every space. Only the storage-bound pieces are per space.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::sync::OnceCell;
use tracing::{error, info, warn};

use assistant_core::tool::{ToolHandler, TurnToolSource};
use assistant_core::types::agent::OrgConfig;
use assistant_core::{CodeSandbox, LlmProvider, MessageBus};
use assistant_skills::{SkillDef, SkillSource};
use assistant_storage::{
    OrgPoolFactory, PersonaStore as _, ScopedMessageBus, StorageLayer, registry::SkillRegistry,
};
use assistant_tool_executor::ToolExecutor;
use assistant_transcription::{AudioStore, TtsProvider};

use crate::interaction::{
    InteractionBroker, InteractionKinds, InteractiveConfirmation, RoutedConfirmation,
};
use crate::orchestrator::{ConfirmationCallback, Orchestrator};
use crate::org_context::{OrgContext, OrgContexts};
use crate::run_code::register_run_code;
use crate::user_rules::StoredUserRules;

type SpaceKey = (String, String);
type Slot = Arc<OnceCell<Arc<SpaceRuntime>>>;

/// The orchestrator stack of one space.
pub struct SpaceRuntime {
    pub org_slug: String,
    pub space_slug: String,
    /// The settings of the org this space belongs to.
    pub config: Arc<OrgConfig>,
    /// The LLM client of the org this space belongs to.
    pub llm: Arc<dyn LlmProvider>,
    pub storage: Arc<StorageLayer>,
    pub registry: Arc<SkillRegistry>,
    pub executor: Arc<ToolExecutor>,
    pub orchestrator: Arc<Orchestrator>,
    pub bus: Arc<dyn MessageBus>,
    /// Asks the turn's owner questions (ADR-0017). `None` unless the runtimes
    /// were built with [`SpaceRuntimes::with_interactions`].
    pub interactions: Option<Arc<InteractionBroker>>,
}

impl SpaceRuntime {}

/// Builds and caches one [`SpaceRuntime`] per `(org, space)`.
pub struct SpaceRuntimes {
    pools: Arc<OrgPoolFactory>,
    orgs: Arc<OrgContexts>,
    confirmation: Option<Arc<dyn ConfirmationCallback>>,
    /// The one sandbox of the process, behind every space's `run-code`.
    code_sandbox: Option<Arc<dyn CodeSandbox>>,
    audio_store: Option<Arc<AudioStore>>,
    voice: Option<Arc<dyn TtsProvider>>,
    shared_bus: Option<Arc<dyn MessageBus>>,
    submit_timeout_secs: Option<u64>,
    interactions: bool,
    turn_tool_source: Option<Arc<dyn TurnToolSource>>,
    ambient_tools: RwLock<Vec<Arc<dyn ToolHandler>>>,
    /// Skills each external MCP server publishes, keyed by server name.
    ambient_skills: RwLock<HashMap<String, Vec<SkillDef>>>,
    slots: Mutex<HashMap<SpaceKey, Slot>>,
    builtins_synced: AtomicBool,
}

impl SpaceRuntimes {
    pub fn new(
        pools: Arc<OrgPoolFactory>,
        orgs: Arc<OrgContexts>,
        confirmation: Option<Arc<dyn ConfirmationCallback>>,
        code_sandbox: Option<Arc<dyn CodeSandbox>>,
    ) -> Self {
        Self {
            pools,
            orgs,
            confirmation,
            code_sandbox,
            audio_store: None,
            voice: None,
            shared_bus: None,
            submit_timeout_secs: None,
            interactions: false,
            turn_tool_source: None,
            ambient_tools: RwLock::new(Vec::new()),
            ambient_skills: RwLock::new(HashMap::new()),
            slots: Mutex::new(HashMap::new()),
            builtins_synced: AtomicBool::new(false),
        }
    }

    /// Share one audio store between every space's orchestrator.
    pub fn with_audio_store(mut self, store: Arc<AudioStore>) -> Self {
        self.audio_store = Some(store);
        self
    }

    /// Register the `voice-response` tool in every space (needs an audio store).
    pub fn with_voice_response(mut self, tts: Arc<dyn TtsProvider>) -> Self {
        self.voice = Some(tts);
        self
    }

    /// Route every space's turns through one broker (NATS), namespaced per
    /// space. Without it each space uses the SQLite bus in its own database.
    pub fn with_shared_bus(mut self, bus: Arc<dyn MessageBus>) -> Self {
        self.shared_bus = Some(bus);
        self
    }

    /// Override the `submit_turn` timeout, which otherwise comes from the
    /// persona or defaults to three hours.
    pub fn with_submit_timeout(mut self, secs: u64) -> Self {
        self.submit_timeout_secs = Some(secs);
        self
    }

    /// Give every space an [`InteractionBroker`] over its own `space.db`, with
    /// the org's `interaction_timeout_secs`. Production bootstraps leave this
    /// off until the client can answer interactions (ADR-0017, D9).
    pub fn with_interactions(mut self) -> Self {
        self.interactions = true;
        self
    }

    /// Let every space's turns ask `source` for the tools only that turn may
    /// use. Unlike [`register_ambient_tool`](Self::register_ambient_tool), what
    /// it returns never enters a registry shared between turns.
    pub fn with_turn_tool_source(mut self, source: Arc<dyn TurnToolSource>) -> Self {
        self.turn_tool_source = Some(source);
        self
    }

    pub fn pools(&self) -> &Arc<OrgPoolFactory> {
        &self.pools
    }

    /// The per-org settings and LLM clients the spaces are built from.
    pub fn orgs(&self) -> &Arc<OrgContexts> {
        &self.orgs
    }

    /// The runtime of `(org_slug, space_slug)`, built on first use.
    ///
    /// Concurrent first calls build it once. Slugs are validated by the pool
    /// factory before they reach the filesystem.
    pub async fn get(&self, org_slug: &str, space_slug: &str) -> Result<Arc<SpaceRuntime>> {
        let slot = {
            let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
            slots
                .entry((org_slug.to_owned(), space_slug.to_owned()))
                .or_default()
                .clone()
        };
        let runtime = slot
            .get_or_try_init(|| self.build(org_slug, space_slug))
            .await?;
        Ok(runtime.clone())
    }

    /// Serve `runtime` for its `(org, space)` instead of building one.
    pub fn insert(&self, runtime: Arc<SpaceRuntime>) {
        let key = (runtime.org_slug.clone(), runtime.space_slug.clone());
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, Arc::new(OnceCell::new_with(Some(runtime))));
    }

    /// Forget a space's runtime (and its pool), e.g. after the space is deleted.
    pub fn evict(&self, org_slug: &str, space_slug: &str) {
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(org_slug.to_owned(), space_slug.to_owned()));
        self.pools.evict_space(org_slug, space_slug);
    }

    /// Every runtime built so far.
    pub fn loaded(&self) -> Vec<Arc<SpaceRuntime>> {
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter_map(|slot| slot.get().cloned())
            .collect()
    }

    /// Register an ambient tool (an MCP tool, say) in every space, including
    /// spaces built later.
    pub fn register_ambient_tool(&self, handler: Arc<dyn ToolHandler>) {
        {
            let mut tools = self
                .ambient_tools
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            tools.retain(|t| t.name() != handler.name());
            tools.push(handler.clone());
        }
        for runtime in self.loaded() {
            runtime.executor.register_ambient_tool(handler.clone());
        }
    }

    /// Remove every ambient tool whose name starts with `prefix`, everywhere.
    pub fn unregister_tools_by_prefix(&self, prefix: &str) {
        self.ambient_tools
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|t| !t.name().starts_with(prefix));
        for runtime in self.loaded() {
            runtime.executor.unregister_tools_by_prefix(prefix);
        }
    }

    /// Replace the skills `server` publishes in every space, including spaces
    /// opened later. An empty list removes them.
    pub async fn set_ambient_skills(&self, server: &str, skills: Vec<SkillDef>) {
        {
            let mut ambient = self
                .ambient_skills
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            if skills.is_empty() {
                ambient.remove(server);
            } else {
                ambient.insert(server.to_owned(), skills.clone());
            }
        }
        for runtime in self.loaded() {
            runtime
                .registry
                .set_mcp_skills(server, skills.clone())
                .await;
        }
    }

    async fn build(&self, org_slug: &str, space_slug: &str) -> Result<Arc<SpaceRuntime>> {
        let OrgContext { config, llm } = self.orgs.get(org_slug)?;
        let storage = self.pools.space_storage(org_slug, space_slug).await?;
        let agent_id = config.agent.id.clone();
        storage.persona_store().ensure_exists(&agent_id).await?;

        let registry = Arc::new(self.load_registry(&storage, &config).await?);
        let ambient_skills = self
            .ambient_skills
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for (server, skills) in ambient_skills {
            registry.set_mcp_skills(&server, skills).await;
        }
        let executor = Arc::new(ToolExecutor::new(
            storage.clone(),
            llm.clone(),
            registry.clone(),
            config.clone(),
        ));
        let bus: Arc<dyn MessageBus> = match &self.shared_bus {
            Some(shared) => Arc::new(ScopedMessageBus::new(
                shared.clone(),
                &format!("{org_slug}.{space_slug}"),
            )),
            None => Arc::new(storage.message_bus()),
        };

        let persona_timeout = storage
            .persona_store()
            .get(&agent_id)
            .await
            .ok()
            .flatten()
            .and_then(|p| p.turn_timeout_secs);
        let mut orchestrator = Orchestrator::new(
            llm.clone(),
            storage.clone(),
            executor.clone(),
            registry.clone(),
            bus.clone(),
            &config,
        );
        let rules = Arc::new(storage.tool_permission_rule_store());
        orchestrator = orchestrator.with_user_rules(Arc::new(StoredUserRules::new(rules.clone())));
        let interactions = self.interactions.then(|| {
            Arc::new(
                InteractionBroker::new(
                    Arc::new(storage.interaction_store()),
                    Arc::new(InteractionKinds::with_builtin()),
                )
                .with_rules(rules)
                .with_timeout(Duration::from_secs(
                    config.permissions.interaction_timeout_secs,
                )),
            )
        });
        if let Some(broker) = &interactions {
            orchestrator = orchestrator.with_interaction_broker(broker.clone());
        }
        if let Some(callback) = self.confirmation_for(interactions.as_ref()) {
            orchestrator = orchestrator.with_confirmation_callback(callback);
        }
        if let Some(source) = &self.turn_tool_source {
            orchestrator = orchestrator.with_turn_tool_source(source.clone(), org_slug, space_slug);
        }
        if let Some(store) = &self.audio_store {
            orchestrator = orchestrator.with_audio_store(store.clone());
        }
        if let Some(tts) = &self.voice {
            orchestrator = orchestrator.with_tts(tts.clone());
        }
        if let Some(secs) = self.submit_timeout_secs.or(persona_timeout) {
            orchestrator = orchestrator.with_submit_timeout(secs);
        }
        let orchestrator = Arc::new(orchestrator);
        executor.set_subagent_runner(orchestrator.clone());
        register_run_code(
            &executor,
            self.code_sandbox.clone(),
            &config.permissions.limits,
            &config.sandbox.network,
        );

        let ambient = self
            .ambient_tools
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for handler in ambient {
            executor.register_ambient_tool(handler);
        }
        if let (Some(tts), Some(store)) = (&self.voice, &self.audio_store) {
            executor.register_voice_response(tts.clone(), store.clone());
        }
        if let Some(images) = &config.images {
            // A broken [images] section disables the tool, not the space.
            match assistant_llm_provider::images::build_image_provider(images, &config.llm).await {
                Ok(Some(provider)) => {
                    executor.register_image_generate(provider, Arc::new(storage.attachment_store()))
                }
                Ok(None) => {}
                Err(e) => error!(
                    org = org_slug,
                    space = space_slug,
                    error = %e,
                    "Image generation is unavailable; image-generate is not offered"
                ),
            }
        }

        info!(org = org_slug, space = space_slug, "built space runtime");
        Ok(Arc::new(SpaceRuntime {
            org_slug: org_slug.to_owned(),
            space_slug: space_slug.to_owned(),
            config,
            llm,
            storage,
            registry,
            executor,
            orchestrator,
            bus,
            interactions,
        }))
    }

    /// The callback a space's orchestrator asks. Without interactions it is
    /// the one the embedder supplied. With them, undecided calls on turns a
    /// person watches go to the owner through `broker`; a REPL's terminal
    /// keeps answering its own `Interface::Cli` turns.
    fn confirmation_for(
        &self,
        broker: Option<&Arc<InteractionBroker>>,
    ) -> Option<Arc<dyn ConfirmationCallback>> {
        let Some(broker) = broker else {
            return self.confirmation.clone();
        };
        let interactive: Arc<dyn ConfirmationCallback> =
            Arc::new(InteractiveConfirmation::new(broker.clone()));
        Some(match &self.confirmation {
            Some(terminal) => Arc::new(RoutedConfirmation::new(terminal.clone(), interactive)),
            None => interactive,
        })
    }

    async fn load_registry(
        &self,
        storage: &StorageLayer,
        config: &OrgConfig,
    ) -> Result<SkillRegistry> {
        let registry = SkillRegistry::new(storage.pool.clone())
            .await
            .context("Failed to create skill registry")?
            .with_user_skills_dir(self.pools.base_dir().join("skills"));
        registry
            .load_embedded()
            .await
            .context("Failed to load embedded builtin skills")?;
        self.sync_builtins_once(&registry);

        let project_root = std::env::current_dir().ok();
        let dirs =
            crate::bootstrap::skill_dirs(self.pools.base_dir(), config, project_root.as_deref());
        let dirs: Vec<(&Path, SkillSource)> =
            dirs.iter().map(|(p, s)| (p.as_path(), s.clone())).collect();
        registry
            .load_from_dirs(&dirs)
            .await
            .context("Failed to load skills from directories")?;
        Ok(registry)
    }

    /// Keep `{base}/skills` in step with the embedded skills, once per process:
    /// the directory is shared by every space.
    fn sync_builtins_once(&self, registry: &SkillRegistry) {
        if self.builtins_synced.swap(true, Ordering::SeqCst) {
            return;
        }
        let target = self.pools.base_dir().join("skills");
        match registry.sync_builtins_to_disk(&target) {
            Ok(updated) if !updated.is_empty() => {
                info!(
                    "Synced {} built-in skill(s) to disk: {}",
                    updated.len(),
                    updated.join(", ")
                );
            }
            Err(e) => warn!("Failed to sync built-in skills to disk: {e}"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use uuid::Uuid;

    use assistant_core::CodeOutcome;
    use assistant_core::auth::AuthContext;
    use assistant_core::types::agent::OrgConfig;
    use assistant_core::types::conversation::{ExecutionContext, Interface};
    use assistant_llm_provider::scripted::ScriptedLlmProvider;
    use assistant_storage::{ConversationStore as _, OrgPoolFactory, SqliteConversationStore};
    use assistant_test_support::ScriptedCodeSandbox;

    use super::*;
    use crate::orchestrator::SubmitTurn;

    fn runtimes(base: &std::path::Path) -> Arc<SpaceRuntimes> {
        let mut config = OrgConfig::default();
        config.memory.enabled = false;
        Arc::new(
            SpaceRuntimes::new(
                Arc::new(OrgPoolFactory::new(base)),
                Arc::new(OrgContexts::fixed(
                    config,
                    Arc::new(ScriptedLlmProvider::new()),
                )),
                None,
                None,
            )
            .with_submit_timeout(10),
        )
    }

    #[tokio::test]
    async fn every_space_runs_code_in_the_one_sandbox_under_its_orgs_limits() {
        let tmp = tempfile::tempdir().unwrap();
        for (org, memory_mb) in [("acme", 64), ("globex", 256)] {
            let host = format!("[[sandbox.network.hosts]]\nhost = \"{org}.example\"\n");
            let path = assistant_core::org_config_path(tmp.path(), org).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                format!(
                    "[llm]\nprovider = \"ollama\"\nmodel = \"m\"\n\n[memory]\nenabled = false\n\n[permissions.limits]\ncode_max_memory_mb = {memory_mb}\n{host}"
                ),
            )
            .unwrap();
        }
        let sandbox = Arc::new(
            ScriptedCodeSandbox::new()
                .with_outcome(CodeOutcome::default())
                .with_outcome(CodeOutcome::default()),
        );
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::from_files(tmp.path())),
            None,
            Some(sandbox.clone()),
        );

        for org in ["acme", "globex"] {
            let space = runtimes.get(org, "main").await.unwrap();
            let params = HashMap::from([("code".to_string(), serde_json::json!("1"))]);
            let output = space
                .executor
                .execute("run-code", params, &turn())
                .await
                .unwrap();
            assert!(output.success, "{org}: {}", output.content);
        }

        let memory: Vec<u64> = sandbox
            .requests()
            .iter()
            .map(|request| request.limits.max_memory_bytes / 1024 / 1024)
            .collect();
        assert_eq!(memory, [64, 256], "one sandbox, each org's own limits");

        let hosts: Vec<Vec<String>> = sandbox
            .requests()
            .iter()
            .map(|request| {
                let hosts = request.network.hosts.iter();
                hosts.map(|entry| entry.host.clone()).collect()
            })
            .collect();
        assert_eq!(hosts, [["acme.example"], ["globex.example"]]);
    }

    /// Every built-in a space's code may call. Adding one is a deliberate
    /// change.
    #[tokio::test]
    async fn a_space_lets_code_call_only_these_built_ins() {
        let tmp = tempfile::tempdir().unwrap();
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::fixed(
                OrgConfig::default(),
                Arc::new(ScriptedLlmProvider::new()),
            )),
            None,
            Some(Arc::new(ScriptedCodeSandbox::new())),
        );

        let space = runtimes.get("acme", "main").await.unwrap();

        let tools = space.executor.list_tools();
        let registered: Vec<&str> = tools.iter().map(|tool| tool.name()).collect();
        for name in ["run-code", "agent"] {
            assert!(registered.contains(&name), "{name}: {registered:?}");
        }
        let mut callable: Vec<&str> = tools
            .iter()
            .filter(|tool| tool.callable_from_code())
            .map(|tool| tool.name())
            .collect();
        callable.sort_unstable();
        assert_eq!(
            callable,
            [
                "bash",
                "file-edit",
                "file-read",
                "file-search",
                "file-write",
                "web-fetch",
                "web-search",
            ]
        );
    }

    #[tokio::test]
    async fn without_a_sandbox_no_space_offers_run_code() {
        let tmp = tempfile::tempdir().unwrap();
        let space = runtimes(tmp.path()).get("acme", "main").await.unwrap();
        assert!(space.executor.handler("run-code").is_none());
    }

    fn turn() -> ExecutionContext {
        ExecutionContext {
            conversation_id: Uuid::nil(),
            agent_id: "default".to_string(),
            turn: 0,
            interface: Interface::Scheduler,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        }
    }

    #[tokio::test]
    async fn concurrent_first_calls_build_one_runtime_per_space() {
        let tmp = tempfile::tempdir().unwrap();
        let runtimes = runtimes(tmp.path());

        let (a1, a2) = tokio::join!(runtimes.get("acme", "alpha"), runtimes.get("acme", "alpha"));
        let (a1, a2) = (a1.unwrap(), a2.unwrap());
        assert!(Arc::ptr_eq(&a1, &a2), "one runtime per (org, space)");

        let beta = runtimes.get("acme", "beta").await.unwrap();
        assert!(!Arc::ptr_eq(&a1, &beta));
        assert!(!Arc::ptr_eq(&a1.storage, &beta.storage));
    }

    #[tokio::test]
    async fn a_space_runs_with_the_llm_and_config_of_its_org() {
        let tmp = tempfile::tempdir().unwrap();
        for (org, model, agent) in [
            ("acme", "acme-model", "ops"),
            ("globex", "globex-model", "dev"),
        ] {
            let path = assistant_core::org_config_path(tmp.path(), org).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                format!(
                    "[llm]\nprovider = \"ollama\"\nmodel = \"{model}\"\n\n[agent]\nid = \"{agent}\"\n\n[memory]\nenabled = false\n"
                ),
            )
            .unwrap();
        }
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::from_files(tmp.path())),
            None,
            None,
        );

        let acme = runtimes.get("acme", "main").await.unwrap();
        let globex = runtimes.get("globex", "main").await.unwrap();

        assert_eq!(acme.llm.model_name(), "acme-model");
        assert_eq!(acme.config.agent.id, "ops");
        assert_eq!(globex.llm.model_name(), "globex-model");
        assert_eq!(globex.config.agent.id, "dev");
    }

    #[tokio::test]
    async fn image_generate_is_offered_only_with_images_configured() {
        use assistant_core::types::images::{ImagesConfig, ImagesProviderKind};
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let tmp = tempfile::tempdir().unwrap();
        let plain = runtimes(tmp.path()).get("acme", "main").await.unwrap();
        assert!(
            plain.executor.handler("image-generate").is_none(),
            "absent without [images]"
        );

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/images/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"data": [
                {"id": "openai/gpt-image-2.6-flare", "architecture": {"input_modalities": ["text", "image"]}, "supported_parameters": {}}
            ]})))
            .mount(&server)
            .await;
        let mut config = OrgConfig::default();
        config.memory.enabled = false;
        config.images = Some(ImagesConfig {
            provider: ImagesProviderKind::OpenRouter,
            enabled: true,
            model: None,
            base_url: Some(server.uri()),
            api_key: Some("sk-or-img".into()),
            output_format: Default::default(),
            quality: None,
            openrouter: Default::default(),
        });
        let tmp = tempfile::tempdir().unwrap();
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::fixed(
                config,
                Arc::new(ScriptedLlmProvider::new()),
            )),
            None,
            None,
        );
        let space = runtimes.get("acme", "main").await.unwrap();
        assert!(
            space.executor.handler("image-generate").is_some(),
            "offered with [images]"
        );
    }

    #[tokio::test]
    async fn interactions_are_dormant_until_enabled() {
        let tmp = tempfile::tempdir().unwrap();
        let plain = runtimes(tmp.path()).get("acme", "main").await.unwrap();
        assert!(
            plain.interactions.is_none(),
            "no broker without the builder"
        );
    }

    #[tokio::test]
    async fn with_interactions_gives_every_space_a_broker_over_its_own_store() {
        use crate::interaction::InteractionRequest;
        use assistant_storage::InteractionStore as _;

        let tmp = tempfile::tempdir().unwrap();
        let mut config = OrgConfig::default();
        config.memory.enabled = false;
        config.permissions.interaction_timeout_secs = 120;
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::fixed(
                config,
                Arc::new(ScriptedLlmProvider::new()),
            )),
            None,
            None,
        )
        .with_interactions();

        let main = runtimes.get("acme", "main").await.unwrap();
        let other = runtimes.get("acme", "other").await.unwrap();
        let broker = main.interactions.clone().expect("broker built");

        let waiting = tokio::spawn(async move {
            broker
                .request(
                    InteractionRequest {
                        conversation_id: "c".into(),
                        run_id: "r".into(),
                        user_id: "u".into(),
                        kind: "question".into(),
                        tool_call_id: None,
                        request: serde_json::json!({"questions": []}),
                        turn_deadline: None,
                    },
                    None,
                )
                .await
        });
        let row = loop {
            let rows = main
                .storage
                .interaction_store()
                .list_for_conversation("c", None)
                .await
                .unwrap();
            if let Some(row) = rows.into_iter().next() {
                break row;
            }
            tokio::task::yield_now().await;
        };
        // `created_at` and `expires_at` come from separate clock reads, so the
        // gap can land on either side of a second boundary.
        let timeout_secs = (row.expires_at - row.created_at).num_seconds();
        assert!(
            (119..=120).contains(&timeout_secs),
            "the configured 120 s timeout, give or take a second: {timeout_secs}"
        );
        assert!(
            other
                .storage
                .interaction_store()
                .list_for_conversation("c", None)
                .await
                .unwrap()
                .is_empty(),
            "another space's store never sees it"
        );
        waiting.abort();
    }

    /// Answers every request `AllowOnce`, like a terminal user typing `y`.
    struct Terminal;

    #[async_trait::async_trait]
    impl ConfirmationCallback for Terminal {
        async fn confirm(
            &self,
            _req: crate::orchestrator::ConfirmationRequest<'_>,
        ) -> crate::orchestrator::ConfirmationAnswer {
            crate::orchestrator::ConfirmationAnswer::AllowOnce
        }
    }

    async fn authorize_make(
        runtime: &SpaceRuntime,
        interface: assistant_core::types::conversation::Interface,
    ) -> Result<(), String> {
        let ctx = assistant_core::types::conversation::ExecutionContext {
            conversation_id: uuid::Uuid::new_v4(),
            agent_id: "t".into(),
            turn: 0,
            interface,
            interactive: true,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: None,
        };
        runtime
            .orchestrator
            .authorize_tool_call(
                "bash",
                &serde_json::json!({"command": "make build"}),
                &ctx,
                false,
                None,
                None,
                None,
            )
            .await
    }

    #[tokio::test]
    async fn a_repl_keeps_its_terminal_for_cli_turns_and_routes_the_rest_to_the_broker() {
        use assistant_core::types::conversation::Interface;

        let tmp = tempfile::tempdir().unwrap();
        let mut config = OrgConfig::default();
        config.memory.enabled = false;
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::fixed(
                config,
                Arc::new(ScriptedLlmProvider::new()),
            )),
            Some(Arc::new(Terminal)),
            None,
        )
        .with_interactions();
        let space = runtimes.get("acme", "main").await.unwrap();

        assert_eq!(authorize_make(&space, Interface::Cli).await, Ok(()));
        // The broker needs a turn owner and a run; this context has neither, so
        // it denies instead of asking the terminal.
        assert!(authorize_make(&space, Interface::Web).await.is_err());
    }

    #[tokio::test]
    async fn without_interactions_the_supplied_callback_answers_every_turn() {
        use assistant_core::types::conversation::Interface;

        let tmp = tempfile::tempdir().unwrap();
        let mut config = OrgConfig::default();
        config.memory.enabled = false;
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::fixed(
                config,
                Arc::new(ScriptedLlmProvider::new()),
            )),
            Some(Arc::new(Terminal)),
            None,
        );
        let space = runtimes.get("acme", "main").await.unwrap();
        assert_eq!(authorize_make(&space, Interface::Web).await, Ok(()));
    }

    #[tokio::test]
    async fn a_traversal_slug_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(runtimes(tmp.path()).get("acme", "../x").await.is_err());
    }

    struct Recording(Mutex<Vec<(String, String, Option<String>)>>);

    #[async_trait::async_trait]
    impl assistant_core::tool::TurnToolSource for Recording {
        async fn tools_for_turn(
            &self,
            scope: &assistant_core::tool::TurnScope<'_>,
        ) -> Vec<Arc<dyn ToolHandler>> {
            self.0.lock().unwrap().push((
                scope.org_slug.into(),
                scope.space_slug.into(),
                scope.user_id.map(|u| u.0.clone()),
            ));
            Vec::new()
        }
    }

    #[tokio::test]
    async fn every_space_asks_the_turn_tool_source_about_its_own_turns() {
        let tmp = tempfile::tempdir().unwrap();
        let source = Arc::new(Recording(Mutex::default()));
        let runtimes = {
            let mut config = OrgConfig::default();
            config.memory.enabled = false;
            Arc::new(
                SpaceRuntimes::new(
                    Arc::new(OrgPoolFactory::new(tmp.path())),
                    Arc::new(OrgContexts::fixed(
                        config,
                        Arc::new(ScriptedLlmProvider::new()),
                    )),
                    None,
                    None,
                )
                .with_submit_timeout(10)
                .with_turn_tool_source(source.clone()),
            )
        };
        let mut auth = AuthContext::system();
        auth.user_id = assistant_core::identity::UserId::from("usr_u");

        for space in ["alpha", "beta"] {
            let runtime = runtimes.get("acme", space).await.unwrap();
            let worker = runtime.orchestrator.clone();
            tokio::spawn(async move { worker.run_worker("worker").await });
            tokio::time::timeout(
                Duration::from_secs(10),
                runtime.orchestrator.submit(
                    SubmitTurn::new("hello", Uuid::new_v4(), Interface::Web).with_auth(&auth),
                ),
            )
            .await
            .unwrap()
            .unwrap();
        }

        let mut seen = source.0.lock().unwrap().clone();
        seen.sort();
        assert_eq!(
            seen,
            vec![
                (
                    "acme".to_string(),
                    "alpha".to_string(),
                    Some("usr_u".to_string())
                ),
                (
                    "acme".to_string(),
                    "beta".to_string(),
                    Some("usr_u".to_string())
                ),
            ]
        );
    }

    #[tokio::test]
    async fn a_turn_submitted_in_one_space_persists_only_there() {
        let tmp = tempfile::tempdir().unwrap();
        let runtimes = runtimes(tmp.path());
        let alpha = runtimes.get("acme", "alpha").await.unwrap();
        let beta = runtimes.get("acme", "beta").await.unwrap();

        let worker = beta.orchestrator.clone();
        tokio::spawn(async move { worker.run_worker("beta-worker").await });

        let conversation = Uuid::new_v4();
        tokio::time::timeout(
            Duration::from_secs(10),
            beta.orchestrator.submit(
                SubmitTurn::new("hello", conversation, Interface::Web)
                    .with_auth(&AuthContext::system()),
            ),
        )
        .await
        .unwrap()
        .unwrap();

        let history_in = |rt: &SpaceRuntime| {
            let store = SqliteConversationStore::for_agent(rt.storage.pool.clone(), "default");
            async move { store.load_history(conversation).await.unwrap() }
        };
        assert!(
            history_in(&beta).await.len() >= 2,
            "the turn lands in beta's database"
        );
        assert!(
            history_in(&alpha).await.is_empty(),
            "alpha's database is untouched"
        );
    }

    struct EchoTool;

    #[async_trait::async_trait]
    impl ToolHandler for EchoTool {
        fn name(&self) -> &str {
            "mcp-echo"
        }
        fn description(&self) -> &str {
            "echo"
        }
        fn params_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }
        async fn run(
            &self,
            _params: std::collections::HashMap<String, serde_json::Value>,
            _ctx: &assistant_core::types::conversation::ExecutionContext,
        ) -> Result<assistant_core::tool::ToolOutput> {
            Ok(assistant_core::tool::ToolOutput::success("echo"))
        }
    }

    fn has_tool(rt: &SpaceRuntime, name: &str) -> bool {
        rt.executor.list_tools().iter().any(|t| t.name() == name)
    }

    #[tokio::test]
    async fn ambient_tools_reach_existing_and_later_spaces() {
        let tmp = tempfile::tempdir().unwrap();
        let runtimes = runtimes(tmp.path());
        let alpha = runtimes.get("acme", "alpha").await.unwrap();

        runtimes.register_ambient_tool(Arc::new(EchoTool));
        let beta = runtimes.get("acme", "beta").await.unwrap();
        assert!(has_tool(&alpha, "mcp-echo"));
        assert!(has_tool(&beta, "mcp-echo"));

        runtimes.unregister_tools_by_prefix("mcp-");
        let gamma = runtimes.get("acme", "gamma").await.unwrap();
        assert!(!has_tool(&alpha, "mcp-echo"));
        assert!(!has_tool(&gamma, "mcp-echo"));
    }

    fn mcp_skill(server: &str, name: &str) -> assistant_skills::SkillDef {
        assistant_skills::SkillDef {
            name: format!("{server}__{name}"),
            description: "remote".into(),
            license: None,
            compatibility: None,
            allowed_tools: Vec::new(),
            metadata: HashMap::new(),
            body: "body".into(),
            dir: std::path::PathBuf::from("/nonexistent"),
            source: SkillSource::Mcp {
                server: server.into(),
            },
        }
    }

    async fn has_skill(rt: &SpaceRuntime, name: &str) -> bool {
        rt.registry.get(name).await.is_some()
    }

    #[tokio::test]
    async fn ambient_skills_reach_existing_and_later_spaces() {
        let tmp = tempfile::tempdir().unwrap();
        let runtimes = runtimes(tmp.path());
        let alpha = runtimes.get("acme", "alpha").await.unwrap();

        runtimes
            .set_ambient_skills("remote", vec![mcp_skill("remote", "deploy")])
            .await;
        let beta = runtimes.get("acme", "beta").await.unwrap();
        assert!(has_skill(&alpha, "remote__deploy").await);
        assert!(has_skill(&beta, "remote__deploy").await);

        runtimes.set_ambient_skills("remote", Vec::new()).await;
        let gamma = runtimes.get("acme", "gamma").await.unwrap();
        assert!(!has_skill(&alpha, "remote__deploy").await);
        assert!(!has_skill(&gamma, "remote__deploy").await);
    }

    #[tokio::test]
    async fn a_shared_bus_is_namespaced_per_space() {
        use assistant_core::topic;
        let tmp = tempfile::tempdir().unwrap();
        let shared: Arc<dyn MessageBus> = Arc::new(assistant_storage::InMemoryMessageBus::new());
        let mut config = OrgConfig::default();
        config.memory.enabled = false;
        let runtimes = SpaceRuntimes::new(
            Arc::new(OrgPoolFactory::new(tmp.path())),
            Arc::new(OrgContexts::fixed(
                config,
                Arc::new(ScriptedLlmProvider::new()),
            )),
            None,
            None,
        )
        .with_shared_bus(shared);
        let alpha = runtimes.get("acme", "alpha").await.unwrap();
        let beta = runtimes.get("acme", "beta").await.unwrap();

        beta.bus
            .publish(assistant_core::PublishRequest::new(
                topic::TURN_REQUEST,
                serde_json::json!({}),
            ))
            .await
            .unwrap();

        assert!(
            alpha
                .bus
                .claim(topic::TURN_REQUEST, "alpha-worker")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            beta.bus
                .claim(topic::TURN_REQUEST, "beta-worker")
                .await
                .unwrap()
                .is_some()
        );
    }
}
