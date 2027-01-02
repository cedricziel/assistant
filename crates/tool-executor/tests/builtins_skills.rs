//! Coverage tests for the `skill` tool.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use assistant_core::types::conversation::{ExecutionContext, Interface};
use assistant_core::{ToolHandler, ToolOutput};
use assistant_llm_provider::scripted::ScriptedLlmProvider;
use assistant_skills::{SkillDef, SkillSource};
use assistant_storage::{SkillRegistry, StorageLayer};
use assistant_tool_executor::builtins::SkillHandler;

fn ctx() -> ExecutionContext {
    ExecutionContext {
        conversation_id: uuid::Uuid::new_v4(),
        agent_id: "default".into(),
        turn: 0,
        interface: Interface::Cli,
        interactive: false,
        run_id: None,
        allowed_tools: None,
        depth: 0,
        user_id: None,
        org_id: None,
        space_id: None,
    }
}

fn skill(name: &str, body: &str) -> SkillDef {
    SkillDef {
        name: name.to_string(),
        description: format!("about {name}"),
        license: None,
        compatibility: None,
        allowed_tools: Vec::new(),
        metadata: HashMap::new(),
        body: body.to_string(),
        dir: PathBuf::from(format!("/tmp/{name}")),
        source: SkillSource::Builtin,
    }
}

async fn run(skills: Vec<SkillDef>, operations: Value) -> ToolOutput {
    let storage = Arc::new(StorageLayer::new_in_memory().await.unwrap());
    let registry = Arc::new(SkillRegistry::new(storage.pool.clone()).await.unwrap());
    for skill in skills {
        registry.register(skill).await.unwrap();
    }
    let stats = Arc::new(storage.skill_execution_store());
    SkillHandler::new(
        storage,
        Arc::new(ScriptedLlmProvider::new()),
        registry,
        stats,
    )
    .run(
        HashMap::from([("operations".to_string(), operations)]),
        &ctx(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn several_skills_load_in_one_call() {
    let out = run(
        vec![skill("alpha", "Alpha steps."), skill("beta", "Beta steps.")],
        json!([{"action": "load", "name": "alpha"}, {"action": "load", "name": "beta"}]),
    )
    .await;
    assert!(out.success, "{}", out.content);
    assert!(out.content.contains("Alpha steps."), "{}", out.content);
    assert!(out.content.contains("Beta steps."), "{}", out.content);
    assert_eq!(out.data, Some(json!({"loaded_skill": "beta"})));
}

#[tokio::test]
async fn a_failed_load_keeps_the_other_results() {
    let out = run(
        vec![skill("alpha", "Alpha steps."), skill("empty", "")],
        json!([
            {"action": "load", "name": "alpha"},
            {"action": "load", "name": "missing"},
            {"action": "load", "name": "empty"}
        ]),
    )
    .await;
    assert!(!out.success);
    assert!(out.content.contains("Alpha steps."), "{}", out.content);
    assert_eq!(out.data, Some(json!({"loaded_skill": "alpha"})));
    assert!(
        out.content.contains("'missing' not found"),
        "{}",
        out.content
    );
    assert!(
        out.content.contains("'empty' has no body"),
        "{}",
        out.content
    );
}

#[tokio::test]
async fn load_without_a_name_is_rejected() {
    let out = run(vec![], json!([{"action": "load"}])).await;
    assert!(!out.success);
    assert!(out.content.contains("name"), "{}", out.content);
}

#[tokio::test]
async fn list_shows_registered_skills() {
    let out = run(vec![skill("alpha", "Steps.")], json!([{"action": "list"}])).await;
    assert!(out.success, "{}", out.content);
    assert!(out.content.contains("alpha"), "{}", out.content);
    assert!(out.content.contains("about alpha"), "{}", out.content);
    assert_eq!(out.data, None, "listing loads nothing");

    let none = run(vec![], json!([{"action": "list"}])).await;
    assert!(none.success);
    assert!(none.content.contains("No skills"), "{}", none.content);
}

#[tokio::test]
async fn analyzing_a_skill_that_never_ran_says_so() {
    let out = run(
        vec![skill("alpha", "Steps.")],
        json!([{"action": "analyze", "name": "alpha"}]),
    )
    .await;
    assert!(out.success, "{}", out.content);
    assert!(
        out.content
            .contains("No execution history found for 'alpha'"),
        "{}",
        out.content
    );
}
