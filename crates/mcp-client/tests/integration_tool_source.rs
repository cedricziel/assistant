//! `IntegrationToolSource`: which integration tools a turn gets, and under what
//! names, for a user in a space.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeZone, Utc};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use assistant_core::clock::FakeClock;
use assistant_core::identity::{OrgId, SpaceId, UserId};
use assistant_core::integrations::{
    CredentialKind, CredentialMode, CredentialStatus, EffectiveIntegrations,
    InMemoryIntegrationStore, Integration, IntegrationAuthKind, IntegrationCredentialStore,
    IntegrationLayer, IntegrationPolicy, IntegrationStore, IntegrationToolStore, IntegrationTrust,
    ListedTool, SecretBox, StoredCredential, ToolPolicy, ToolPolicyRow, credential_aad,
};
use assistant_core::mcp_app::{McpAppServers, McpAppTool};
use assistant_core::permission::McpPolicy;
use assistant_core::secret::Secret;
use assistant_core::store::{InMemoryOrgStore, InMemorySpaceStore, OrgStore, Organization, Space};
use assistant_core::tool::{ToolHandler, TurnScope, TurnToolSource};
use assistant_mcp_client::{ConnectionsConfig, IntegrationConnections, IntegrationToolSource};

fn at(secs: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + secs, 0).unwrap()
}

/// One MCP server whose single tool is `ping`.
struct Server {
    delay: Option<Duration>,
    healthy: bool,
    /// How long `tools/list` takes; changeable mid-test.
    list_delay: Arc<std::sync::Mutex<Option<Duration>>>,
    /// Also lists `widget`, a tool only an MCP App may call.
    app_only_tool: bool,
    /// Whether `ping` is marked read-only.
    read_only: bool,
}

impl Respond for Server {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        if !self.healthy {
            return ResponseTemplate::new(500);
        }
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let id = body["id"].clone();
        let reply = |result: Value| {
            let response = ResponseTemplate::new(200)
                .insert_header("mcp-session-id", "s")
                .set_body_json(json!({"jsonrpc": "2.0", "id": id, "result": result}));
            match self.delay {
                Some(delay) => response.set_delay(delay),
                None => response,
            }
        };
        match body["method"].as_str().unwrap_or_default() {
            // A server from before `server/discover`: the client falls back to `initialize`.
            "server/discover" => ResponseTemplate::new(200).set_body_json(
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not found"}}),
            ),
            "initialize" => reply(json!({
                "protocolVersion": body["params"]["protocolVersion"],
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "s", "version": "1"},
            })),
            "tools/list" => {
                let mut tools = vec![json!({
                    "name": "ping", "description": "ping", "inputSchema": {"type": "object"},
                    "annotations": {"readOnlyHint": self.read_only},
                })];
                if self.app_only_tool {
                    tools.push(json!({
                        "name": "widget", "description": "widget", "inputSchema": {"type": "object"},
                        "_meta": {"ui": {"visibility": ["app"]}},
                    }));
                }
                let response = reply(json!({ "tools": tools }));
                match *self.list_delay.lock().unwrap() {
                    Some(delay) => response.set_delay(delay),
                    None => response,
                }
            }
            _ => ResponseTemplate::new(202),
        }
    }
}

async fn serve(delay: Option<Duration>, healthy: bool) -> MockServer {
    serve_with(Server {
        delay,
        healthy,
        list_delay: Arc::default(),
        app_only_tool: false,
        read_only: false,
    })
    .await
}

async fn serve_with(script: Server) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(script)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(405))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    server
}

struct World {
    store: Arc<InMemoryIntegrationStore>,
    secrets: Arc<SecretBox>,
    clock: FakeClock,
    source: IntegrationToolSource,
}

const U: &str = "usr_u";
const V: &str = "usr_v";

impl World {
    async fn new(config: ConnectionsConfig) -> Self {
        let store = Arc::new(InMemoryIntegrationStore::new());
        let tools = store.tool_store();
        Self::with_tool_store(config, store, tools).await
    }

    async fn with_tool_store(
        config: ConnectionsConfig,
        store: Arc<InMemoryIntegrationStore>,
        tools: Arc<dyn IntegrationToolStore>,
    ) -> Self {
        // The scripted servers speak plain HTTP.
        let config = ConnectionsConfig {
            allow_plain_http: true,
            ..config
        };
        let secrets = Arc::new(SecretBox::from_key([5; 32]));
        let credentials = store.credential_store();
        let clock = FakeClock::new(at(0));
        let connections = Arc::new(
            IntegrationConnections::new(
                store.clone(),
                credentials.clone(),
                store.health_store(),
                store.tool_store(),
                secrets.clone(),
                Arc::new(clock.clone()),
            )
            .with_config(config),
        );
        let orgs = Arc::new(InMemoryOrgStore::default());
        orgs.create_org(&Organization {
            id: OrgId::from("org_1"),
            name: "Acme".into(),
            slug: "acme".into(),
            auth_mode: "password".into(),
            created_at: at(0),
            updated_at: at(0),
        })
        .await
        .unwrap();
        let spaces = Arc::new(InMemorySpaceStore::default());
        for (id, slug) in [("sp_eng", "eng"), ("sp_sales", "sales")] {
            assistant_core::store::SpaceStore::create_space(
                spaces.as_ref(),
                &Space {
                    id: SpaceId::from(id),
                    org_id: OrgId::from("org_1"),
                    name: slug.into(),
                    slug: slug.into(),
                    created_at: at(0),
                    updated_at: at(0),
                },
            )
            .await
            .unwrap();
        }
        // The fixtures are custom URLs, which the default policy forbids below the org.
        let mut policy = IntegrationPolicy::default_for(OrgId::from("org_1"));
        policy.allow_custom_urls = true;
        store.put_policy(&policy).await.unwrap();
        let effective = Arc::new(EffectiveIntegrations::new(
            store.clone(),
            credentials,
            tools,
            secrets.key_id(),
        ));
        let source = IntegrationToolSource::new(effective, connections, orgs, spaces);
        Self {
            store,
            secrets,
            clock,
            source,
        }
    }

    async fn add(
        &self,
        id: &str,
        layer: IntegrationLayer,
        url: &str,
        trust: IntegrationTrust,
        mode: CredentialMode,
        mutate: impl FnOnce(&mut Integration),
    ) -> Integration {
        let mut integration = Integration {
            id: id.into(),
            org_id: OrgId::from("org_1"),
            layer,
            space_id: (layer == IntegrationLayer::Space).then(|| SpaceId::from("sp_eng")),
            owner_user_id: (layer == IntegrationLayer::User).then(|| UserId::from(U)),
            catalog_entry_id: None,
            connect_url: url.into(),
            slug: "linear".into(),
            name: id.into(),
            auth_kind: IntegrationAuthKind::None,
            header_name: None,
            header_value_prefix: None,
            credential_mode: mode,
            trust,
            enabled: true,
            oauth_client_id_override: None,
            created_at: at(0),
            updated_at: at(0),
        };
        mutate(&mut integration);
        self.store.create(&integration).await.unwrap();
        integration
    }

    /// An integration that needs no credential, so every user qualifies.
    async fn open(&self, id: &str, layer: IntegrationLayer, url: &str, trust: IntegrationTrust) {
        self.add(id, layer, url, trust, CredentialMode::Shared, |i| {
            if layer == IntegrationLayer::User {
                i.credential_mode = CredentialMode::PerUser;
            }
        })
        .await;
    }

    async fn names(&self, user: Option<&str>, space: &str) -> Vec<String> {
        let user = user.map(UserId::from);
        let mut names: Vec<String> = self
            .tools(user.as_ref(), "acme", space)
            .await
            .iter()
            .map(|h| h.name().to_string())
            .collect();
        names.sort();
        names
    }

    async fn tools(
        &self,
        user: Option<&UserId>,
        org: &str,
        space: &str,
    ) -> Vec<Arc<dyn ToolHandler>> {
        self.source
            .tools_for_turn(&TurnScope {
                org_slug: org,
                space_slug: space,
                user_id: user,
            })
            .await
    }
}

#[tokio::test]
async fn a_user_gets_org_space_and_user_tools_under_their_layer_names() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    for (id, layer) in [
        ("int_o", IntegrationLayer::Org),
        ("int_s", IntegrationLayer::Space),
        ("int_u", IntegrationLayer::User),
    ] {
        world
            .open(id, layer, &server.uri(), IntegrationTrust::Trust)
            .await;
    }

    assert_eq!(
        world.names(Some(U), "eng").await,
        vec![
            "mcp__org_linear__ping",
            "mcp__space_linear__ping",
            "mcp__user_linear__ping"
        ]
    );
}

#[tokio::test]
async fn another_user_in_the_same_space_does_not_get_the_first_users_tools() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    for (id, layer) in [
        ("int_o", IntegrationLayer::Org),
        ("int_s", IntegrationLayer::Space),
        ("int_u", IntegrationLayer::User),
    ] {
        world
            .open(id, layer, &server.uri(), IntegrationTrust::Trust)
            .await;
    }

    assert_eq!(
        world.names(Some(V), "eng").await,
        vec!["mcp__org_linear__ping", "mcp__space_linear__ping"]
    );
}

#[tokio::test]
async fn a_tool_only_an_app_may_call_is_not_offered_to_the_persona() {
    let server = serve_with(Server {
        delay: None,
        healthy: true,
        list_delay: Arc::default(),
        app_only_tool: true,
        read_only: false,
    })
    .await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;

    assert_eq!(
        world.names(Some(U), "eng").await,
        vec!["mcp__org_linear__ping"]
    );
}

#[tokio::test]
async fn an_app_reaches_its_integration_with_the_callers_own_access() {
    let server = serve_with(Server {
        delay: None,
        healthy: true,
        list_delay: Arc::default(),
        app_only_tool: true,
        read_only: false,
    })
    .await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_u",
            IntegrationLayer::User,
            &server.uri(),
            IntegrationTrust::Confirm,
        )
        .await;
    let (u, v) = (UserId::from(U), UserId::from(V));
    let scope = |user| TurnScope {
        org_slug: "acme",
        space_slug: "eng",
        user_id: Some(user),
    };

    let found = world
        .source
        .server(&scope(&u), "user_linear")
        .await
        .unwrap()
        .expect("the owner reaches their integration");
    assert_eq!(
        found.tool("widget"),
        Some(McpAppTool {
            visible_to_app: true,
            needs_confirmation: true,
            policy: McpPolicy::Unset { read_only: false },
        }),
        "an app-only tool is listed for the app, and trust decides confirmation"
    );
    assert!(
        world
            .source
            .server(&scope(&v), "user_linear")
            .await
            .unwrap()
            .is_none(),
        "another user cannot reach it"
    );
}

#[tokio::test]
async fn a_space_integration_belongs_to_its_space_only() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_s",
            IntegrationLayer::Space,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;

    assert_eq!(world.names(Some(U), "sales").await, Vec::<String>::new());
}

#[tokio::test]
async fn a_per_user_integration_gives_each_user_their_own_credential() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    let integration = world
        .add(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Trust,
            CredentialMode::PerUser,
            |i| {
                i.auth_kind = IntegrationAuthKind::Header;
                i.header_name = Some("authorization".into());
                i.header_value_prefix = Some("Bearer ".into());
            },
        )
        .await;
    let aad = credential_aad(&integration.id, Some(U), "header");
    let sealed = world
        .secrets
        .seal(&Secret::new("token-u"), aad.as_bytes())
        .unwrap();
    let credentials = world.store.credential_store();
    credentials
        .put(&StoredCredential {
            integration_id: integration.id.clone(),
            subject_user_id: Some(UserId::from(U)),
            kind: CredentialKind::Header,
            ciphertext: sealed.ciphertext,
            nonce: sealed.nonce,
            key_id: sealed.key_id,
            expires_at: None,
            status: CredentialStatus::Ready,
            updated_at: at(0),
        })
        .await
        .unwrap();

    assert_eq!(
        world.names(Some(U), "eng").await,
        vec!["mcp__org_linear__ping"]
    );
    assert_eq!(world.names(Some(V), "eng").await, Vec::<String>::new());
    let seen = server.received_requests().await.unwrap();
    assert!(seen.iter().any(
        |r| r.headers.get("authorization").and_then(|v| v.to_str().ok()) == Some("Bearer token-u")
    ));
}

#[tokio::test]
async fn a_turn_without_a_user_gets_shared_integrations_only() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;
    world
        .open(
            "int_u",
            IntegrationLayer::User,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;

    assert_eq!(
        world.names(None, "eng").await,
        vec!["mcp__org_linear__ping"]
    );
}

#[tokio::test]
async fn a_broken_integration_is_skipped_and_the_rest_still_load() {
    let good = serve(None, true).await;
    let broken = serve(None, false).await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &good.uri(),
            IntegrationTrust::Trust,
        )
        .await;
    world
        .add(
            "int_s",
            IntegrationLayer::Space,
            &broken.uri(),
            IntegrationTrust::Trust,
            CredentialMode::Shared,
            |i| i.slug = "sentry".into(),
        )
        .await;

    assert_eq!(
        world.names(Some(U), "eng").await,
        vec!["mcp__org_linear__ping"]
    );
}

#[tokio::test]
async fn slow_integrations_connect_in_parallel_within_the_timeout() {
    let slow_a = serve(Some(Duration::from_secs(30)), true).await;
    let slow_b = serve(Some(Duration::from_secs(30)), true).await;
    let world = World::new(ConnectionsConfig {
        connect_timeout: Duration::from_millis(400),
        ..ConnectionsConfig::default()
    })
    .await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &slow_a.uri(),
            IntegrationTrust::Trust,
        )
        .await;
    world
        .add(
            "int_s",
            IntegrationLayer::Space,
            &slow_b.uri(),
            IntegrationTrust::Trust,
            CredentialMode::Shared,
            |i| i.slug = "sentry".into(),
        )
        .await;

    let started = Instant::now();
    let names = world.names(Some(U), "eng").await;

    assert!(names.is_empty());
    assert!(
        started.elapsed() < Duration::from_millis(750),
        "two 400 ms timeouts must overlap, took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn an_unknown_org_or_space_yields_no_tools() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;
    let user = UserId::from(U);

    assert!(world.tools(Some(&user), "nope", "eng").await.is_empty());
    assert!(world.tools(Some(&user), "acme", "nope").await.is_empty());
}

/// A tool store that cannot be read.
struct FailingTools;

#[async_trait::async_trait]
impl IntegrationToolStore for FailingTools {
    async fn update_policies(
        &self,
        _: &str,
        _: Option<&SpaceId>,
        _: &BTreeMap<String, Option<ToolPolicy>>,
        _: DateTime<Utc>,
    ) -> anyhow::Result<()> {
        anyhow::bail!("tool store is down")
    }
    async fn list_policies(&self, _: &str) -> anyhow::Result<Vec<ToolPolicyRow>> {
        anyhow::bail!("tool store is down")
    }
    async fn list_applicable_policies(
        &self,
        _: &OrgId,
        _: &SpaceId,
    ) -> anyhow::Result<Vec<ToolPolicyRow>> {
        anyhow::bail!("tool store is down")
    }
    async fn replace_tools(
        &self,
        _: &str,
        _: Option<&UserId>,
        _: &[ListedTool],
        _: DateTime<Utc>,
    ) -> anyhow::Result<()> {
        anyhow::bail!("tool store is down")
    }
    async fn list_tools(&self, _: &str) -> anyhow::Result<Vec<ListedTool>> {
        anyhow::bail!("tool store is down")
    }
}

#[tokio::test]
async fn an_unreadable_tool_policy_leaves_the_turn_without_integration_tools() {
    let server = serve(None, true).await;
    let world = World::with_tool_store(
        ConnectionsConfig::default(),
        Arc::new(InMemoryIntegrationStore::new()),
        Arc::new(FailingTools),
    )
    .await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;

    assert_eq!(world.names(Some(U), "eng").await, Vec::<String>::new());
    assert_eq!(handshakes(&server).await, 0, "nothing is even connected");
}

/// How many `initialize` requests the server has seen.
async fn handshakes(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| {
            serde_json::from_slice::<Value>(&r.body)
                .is_ok_and(|b| b["method"].as_str() == Some("initialize"))
        })
        .count()
}

#[tokio::test]
async fn an_integration_that_stops_answering_costs_the_turn_one_timeout_and_nothing_more() {
    let healthy = serve(None, true).await;
    let list_delay = Arc::new(std::sync::Mutex::new(None));
    let hanging = serve_with(Server {
        delay: None,
        healthy: true,
        list_delay: list_delay.clone(),
        app_only_tool: false,
        read_only: false,
    })
    .await;
    let world = World::new(ConnectionsConfig {
        connect_timeout: Duration::from_millis(300),
        tools_ttl: Duration::from_secs(5 * 60),
        ..ConnectionsConfig::default()
    })
    .await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &healthy.uri(),
            IntegrationTrust::Trust,
        )
        .await;
    world
        .add(
            "int_s",
            IntegrationLayer::Space,
            &hanging.uri(),
            IntegrationTrust::Trust,
            CredentialMode::Shared,
            |i| i.slug = "sentry".into(),
        )
        .await;
    assert_eq!(
        world.names(Some(U), "eng").await.len(),
        2,
        "both load while healthy"
    );

    let before = handshakes(&hanging).await;

    *list_delay.lock().unwrap() = Some(Duration::from_secs(30));
    world.clock.advance(Duration::from_secs(6 * 60));
    let started = Instant::now();
    let names = world.names(Some(U), "eng").await;

    assert_eq!(
        handshakes(&hanging).await,
        before,
        "the turn must skip the hung integration, not reconnect to it"
    );

    assert_eq!(names, vec!["mcp__org_linear__ping"]);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the turn must proceed, took {:?}",
        started.elapsed()
    );
}

/// Set `ping`'s policy on `integration`, for itself or for one space.
async fn set_ping(world: &World, integration: &str, space: Option<&str>, policy: ToolPolicy) {
    let space = space.map(SpaceId::from);
    let changes = BTreeMap::from([("ping".to_owned(), Some(policy))]);
    world
        .store
        .tool_store()
        .update_policies(integration, space.as_ref(), &changes, at(1))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_tool_carries_the_policy_stored_for_the_turns_space() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;
    set_ping(&world, "int_o", None, ToolPolicy::Allow).await;
    set_ping(&world, "int_o", Some("sp_eng"), ToolPolicy::Block).await;

    let user = UserId::from(U);
    for (space, expected) in [("eng", McpPolicy::Block), ("sales", McpPolicy::Allow)] {
        let tools = world.tools(Some(&user), "acme", space).await;
        assert_eq!(tools[0].mcp_policy(), Some(expected), "{space}");
    }
}

#[tokio::test]
async fn a_tool_the_server_marks_read_only_is_judged_as_read_only() {
    let server = serve_with(Server {
        delay: None,
        healthy: true,
        list_delay: Arc::default(),
        app_only_tool: false,
        read_only: true,
    })
    .await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Confirm,
        )
        .await;
    let user = UserId::from(U);
    let scope = TurnScope {
        org_slug: "acme",
        space_slug: "eng",
        user_id: Some(&user),
    };
    let read_only = Some(McpPolicy::Unset { read_only: true });

    let tools = world.tools(Some(&user), "acme", "eng").await;
    assert_eq!(tools[0].mcp_policy(), read_only, "for a turn");

    let app = world.source.server(&scope, "org_linear").await;
    let ping = app.unwrap().unwrap().tool("ping");
    assert_eq!(ping.map(|tool| tool.policy), read_only, "for an app");
}

#[tokio::test]
async fn an_app_reads_the_stored_policy_on_each_call() {
    let server = serve(None, true).await;
    let world = World::new(ConnectionsConfig::default()).await;
    world
        .open(
            "int_o",
            IntegrationLayer::Org,
            &server.uri(),
            IntegrationTrust::Trust,
        )
        .await;
    let user = UserId::from(U);
    let scope = TurnScope {
        org_slug: "acme",
        space_slug: "eng",
        user_id: Some(&user),
    };
    let policy = || async {
        let server = world.source.server(&scope, "org_linear").await;
        server.unwrap().unwrap().tool("ping").unwrap().policy
    };

    assert_eq!(policy().await, McpPolicy::Unset { read_only: false });
    set_ping(&world, "int_o", None, ToolPolicy::Ask).await;
    assert_eq!(policy().await, McpPolicy::Ask);
}
