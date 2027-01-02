//! Two processes on one database file: what each may do while the other
//! holds the write lock.

use std::time::Duration;

use sqlx::SqlitePool;
use tokio::task::JoinHandle;

use assistant_core::identity::OrgId;
use assistant_core::integrations::{
    CredentialMode, Integration, IntegrationAuthKind, IntegrationLayer, IntegrationStore,
    IntegrationTrust,
};
use assistant_core::{ClaimFilter, MessageBus, PublishRequest};
use assistant_storage::{MemoryChunkStore, OrgStorageLayer, StorageLayer};

/// Holds the write lock of `pool`'s database for `held`, then commits.
async fn write_for(pool: &SqlitePool, held: Duration) -> JoinHandle<()> {
    let writer = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    tokio::spawn(async move {
        tokio::time::sleep(held).await;
        writer.commit().await.unwrap();
    })
}

#[tokio::test]
async fn claim_with_nothing_to_claim_does_not_wait_for_the_write_lock() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("space.db");
    let poller = StorageLayer::new(&path).await.unwrap();
    let other = StorageLayer::new(&path).await.unwrap();
    let bus = poller.message_bus();
    bus.publish(PublishRequest::new("turn.request", serde_json::json!({})).with_agent_id("other"))
        .await
        .unwrap();
    let _writer = other.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let filter = ClaimFilter::new().with_agent_id("main");

    // Below the 5 s a claim that queues behind the writer would wait.
    let claimed = tokio::time::timeout(
        Duration::from_secs(4),
        bus.claim_filtered("turn.request", "w1", &filter),
    )
    .await
    .expect("an idle poll must not queue behind a writer")
    .unwrap();

    assert!(claimed.is_none());
}

#[tokio::test]
async fn replacing_memory_chunks_waits_for_another_writer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("space.db");
    let other = StorageLayer::new(&path).await.unwrap();
    // Opened second, so its connection has not used the search index yet.
    let indexer = StorageLayer::new(&path).await.unwrap();
    let writer = write_for(&other.pool, Duration::from_millis(300)).await;

    indexer
        .memory_chunks_store()
        .replace_file_chunks("notes.md", "hash", &["text".to_string()])
        .await
        .unwrap();

    writer.await.unwrap();
}

#[tokio::test]
async fn updating_an_integration_waits_for_another_writer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("org.db");
    let other = OrgStorageLayer::new(&path).await.unwrap();
    let layer = OrgStorageLayer::new(&path).await.unwrap();
    sqlx::query("INSERT INTO organizations (id, name, slug) VALUES ('org_1', 'Acme', 'acme')")
        .execute(layer.pool())
        .await
        .unwrap();
    let store = layer.integration_store();
    let mut integration = Integration {
        id: "int_1".into(),
        org_id: OrgId::from("org_1"),
        layer: IntegrationLayer::Org,
        space_id: None,
        owner_user_id: None,
        catalog_entry_id: None,
        connect_url: "https://mcp.example.com/mcp".into(),
        slug: "linear".into(),
        name: "Linear".into(),
        auth_kind: IntegrationAuthKind::Header,
        header_name: None,
        header_value_prefix: None,
        credential_mode: CredentialMode::Shared,
        trust: IntegrationTrust::Confirm,
        enabled: true,
        oauth_client_id_override: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    store.create(&integration).await.unwrap();
    let writer = write_for(other.pool(), Duration::from_millis(300)).await;

    integration.enabled = false;
    let updated = store.update(&integration).await.unwrap();

    assert!(updated);
    writer.await.unwrap();
}
