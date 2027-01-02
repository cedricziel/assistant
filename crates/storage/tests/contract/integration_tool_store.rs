//! Contract tests for [`IntegrationToolStore`], run against SQLite and in-memory.

use std::collections::BTreeMap;

use assistant_core::identity::{SpaceId, UserId};
use assistant_core::integrations::*;

use super::integration_store::{Fixture, at, integration, memory, org, org_integration, sqlite};

async fn seeded(fx: Fixture) -> Fixture {
    for (id, slug) in [("int_1", "gh"), ("int_2", "linear")] {
        fx.store.create(&org_integration(id, slug)).await.unwrap();
    }
    fx
}

fn eng() -> SpaceId {
    SpaceId::from("sp_eng")
}

fn sales() -> SpaceId {
    SpaceId::from("sp_sales")
}

fn changes(pairs: &[(&str, Option<ToolPolicy>)]) -> BTreeMap<String, Option<ToolPolicy>> {
    pairs
        .iter()
        .map(|(name, policy)| ((*name).to_owned(), *policy))
        .collect()
}

async fn set(
    fx: &Fixture,
    id: &str,
    space: Option<&SpaceId>,
    pairs: &[(&str, Option<ToolPolicy>)],
) {
    fx.tools
        .update_policies(id, space, &changes(pairs), at(1))
        .await
        .unwrap();
}

fn row(id: &str, space: Option<SpaceId>, tool: &str, policy: ToolPolicy) -> ToolPolicyRow {
    ToolPolicyRow {
        integration_id: id.into(),
        space_id: space,
        tool_name: tool.into(),
        policy,
    }
}

/// Order is not part of the contract.
fn sorted(mut rows: Vec<ToolPolicyRow>) -> Vec<ToolPolicyRow> {
    rows.sort_by(|a, b| {
        let key = |r: &ToolPolicyRow| {
            (
                r.integration_id.clone(),
                r.space_id.as_ref().map(|s| s.0.clone()),
                r.tool_name.clone(),
            )
        };
        key(a).cmp(&key(b))
    });
    rows
}

async fn policies(fx: &Fixture, id: &str) -> Vec<ToolPolicyRow> {
    sorted(fx.tools.list_policies(id).await.unwrap())
}

async fn an_update_sets_and_clears_only_the_named_tools(fx: Fixture) {
    use ToolPolicy::{Allow, Ask, Block};
    let fx = seeded(fx).await;
    set(&fx, "int_1", None, &[("a", Some(Allow)), ("b", Some(Ask))]).await;
    set(&fx, "int_1", None, &[("b", Some(Block)), ("c", Some(Ask))]).await;

    assert_eq!(
        policies(&fx, "int_1").await,
        [
            row("int_1", None, "a", Allow),
            row("int_1", None, "b", Block),
            row("int_1", None, "c", Ask),
        ]
    );

    set(&fx, "int_1", None, &[("a", None), ("unset", None)]).await;
    assert_eq!(
        policies(&fx, "int_1").await,
        [row("int_1", None, "b", Block), row("int_1", None, "c", Ask)]
    );
    assert_eq!(policies(&fx, "int_2").await, []);
}

async fn a_spaces_setting_is_kept_apart_from_the_integrations_own(fx: Fixture) {
    use ToolPolicy::{Allow, Ask, Block};
    let fx = seeded(fx).await;
    set(&fx, "int_1", None, &[("a", Some(Allow))]).await;
    set(&fx, "int_1", Some(&eng()), &[("a", Some(Ask))]).await;
    set(&fx, "int_1", Some(&sales()), &[("a", Some(Block))]).await;

    assert_eq!(
        policies(&fx, "int_1").await,
        [
            row("int_1", None, "a", Allow),
            row("int_1", Some(eng()), "a", Ask),
            row("int_1", Some(sales()), "a", Block),
        ]
    );

    set(&fx, "int_1", Some(&eng()), &[("a", None)]).await;
    assert_eq!(
        policies(&fx, "int_1").await,
        [
            row("int_1", None, "a", Allow),
            row("int_1", Some(sales()), "a", Block),
        ]
    );
}

async fn applicable_policies_are_the_own_rows_and_that_spaces(fx: Fixture) {
    use ToolPolicy::{Allow, Ask, Block};
    let fx = seeded(fx).await;
    let mut other = org_integration("int_other", "gh");
    other.org_id = "org_2".into();
    fx.store.create(&other).await.unwrap();
    set(&fx, "int_1", None, &[("a", Some(Allow))]).await;
    set(&fx, "int_1", Some(&eng()), &[("a", Some(Ask))]).await;
    set(&fx, "int_1", Some(&sales()), &[("a", Some(Block))]).await;
    set(&fx, "int_2", None, &[("z", Some(Block))]).await;
    set(&fx, "int_other", None, &[("a", Some(Block))]).await;

    assert_eq!(
        sorted(
            fx.tools
                .list_applicable_policies(&org(), &eng())
                .await
                .unwrap()
        ),
        [
            row("int_1", None, "a", Allow),
            row("int_1", Some(eng()), "a", Ask),
            row("int_2", None, "z", Block),
        ]
    );
}

async fn a_space_cannot_allow_and_the_whole_update_is_refused(fx: Fixture) {
    use ToolPolicy::{Allow, Ask, Block};
    let fx = seeded(fx).await;
    set(&fx, "int_1", Some(&eng()), &[("a", Some(Ask))]).await;

    let error = fx
        .tools
        .update_policies(
            "int_1",
            Some(&eng()),
            &changes(&[("a", Some(Block)), ("b", Some(Allow)), ("c", Some(Ask))]),
            at(2),
        )
        .await
        .unwrap_err();

    assert_eq!(
        error.downcast_ref::<IntegrationStoreError>(),
        Some(&IntegrationStoreError::SpaceCannotAllow { tool: "b".into() }),
        "{error:#}"
    );
    assert_eq!(
        policies(&fx, "int_1").await,
        [row("int_1", Some(eng()), "a", Ask)]
    );
}

async fn policies_need_an_existing_integration(fx: Fixture) {
    let update = changes(&[("a", Some(ToolPolicy::Ask))]);
    assert!(
        fx.tools
            .update_policies("missing", None, &update, at(1))
            .await
            .is_err()
    );
}

async fn a_policy_change_leaves_the_integration_untouched(fx: Fixture) {
    let fx = seeded(fx).await;
    let before = fx.store.get("int_1").await.unwrap();
    set(&fx, "int_1", None, &[("a", Some(ToolPolicy::Block))]).await;
    assert_eq!(fx.store.get("int_1").await.unwrap(), before);
}

async fn deleting_the_integration_drops_its_policies_and_tools(fx: Fixture) {
    let fx = seeded(fx).await;
    set(&fx, "int_1", None, &[("a", Some(ToolPolicy::Block))]).await;
    set(&fx, "int_1", Some(&eng()), &[("a", Some(ToolPolicy::Ask))]).await;
    replace(&fx, "int_1", None, &[tool("a")], 1).await;

    assert!(fx.store.delete("int_1").await.unwrap());
    // The same id again starts clean.
    fx.store
        .create(&org_integration("int_1", "gh"))
        .await
        .unwrap();

    assert_eq!(policies(&fx, "int_1").await, []);
    assert_eq!(listed(&fx, "int_1").await, []);
}

// -- Tool listings --

fn tool(name: &str) -> ListedTool {
    ListedTool {
        name: name.into(),
        description: Some(format!("does {name}")),
        read_only: false,
    }
}

async fn replace(fx: &Fixture, id: &str, subject: Option<&str>, tools: &[ListedTool], secs: i64) {
    let subject = subject.map(UserId::from);
    fx.tools
        .replace_tools(id, subject.as_ref(), tools, at(secs))
        .await
        .unwrap();
}

async fn listed(fx: &Fixture, id: &str) -> Vec<ListedTool> {
    fx.tools.list_tools(id).await.unwrap()
}

async fn names(fx: &Fixture, id: &str) -> Vec<String> {
    listed(fx, id).await.into_iter().map(|t| t.name).collect()
}

async fn a_listing_replaces_only_that_subjects_tools(fx: Fixture) {
    let fx = seeded(fx).await;
    replace(&fx, "int_1", Some("usr_1"), &[tool("old"), tool("a")], 1).await;
    replace(&fx, "int_1", Some("usr_2"), &[tool("theirs")], 2).await;
    replace(&fx, "int_1", None, &[tool("shared")], 3).await;
    assert_eq!(names(&fx, "int_1").await, ["a", "old", "shared", "theirs"]);

    replace(&fx, "int_1", Some("usr_1"), &[tool("a"), tool("new")], 4).await;
    assert_eq!(names(&fx, "int_1").await, ["a", "new", "shared", "theirs"]);

    replace(&fx, "int_1", Some("usr_1"), &[], 5).await;
    assert_eq!(names(&fx, "int_1").await, ["shared", "theirs"]);
    assert_eq!(names(&fx, "int_2").await, Vec::<String>::new());
}

async fn the_union_has_each_tool_once_newest_description_cautious_read_only(fx: Fixture) {
    let fx = seeded(fx).await;
    let mut newer = tool("a");
    newer.description = Some("newer".into());
    newer.read_only = true;
    let mut both = tool("b");
    both.read_only = true;
    // Written newest first, so insertion order cannot stand in for the time.
    replace(&fx, "int_1", Some("usr_1"), &[newer, both.clone()], 20).await;
    replace(&fx, "int_1", Some("usr_2"), &[tool("a"), both.clone()], 10).await;

    let mut a = tool("a");
    a.description = Some("newer".into());
    assert_eq!(listed(&fx, "int_1").await, [a, both]);
}

async fn a_name_listed_twice_by_one_server_is_stored_once(fx: Fixture) {
    let fx = seeded(fx).await;
    let mut second = tool("a");
    second.description = None;
    replace(&fx, "int_1", None, &[tool("a"), second.clone()], 1).await;
    assert_eq!(listed(&fx, "int_1").await, [second]);
}

async fn a_listing_needs_an_existing_integration(fx: Fixture) {
    assert!(
        fx.tools
            .replace_tools("missing", None, &[tool("a")], at(1))
            .await
            .is_err()
    );
}

async fn moving_a_custom_url_forgets_the_old_hosts_tools(fx: Fixture) {
    let mut custom = integration("int_c", IntegrationLayer::Org, None, None, "custom");
    custom.catalog_entry_id = None;
    fx.store.create(&custom).await.unwrap();
    replace(&fx, "int_c", None, &[tool("a")], 1).await;

    custom.connect_url = "https://other.example.com/mcp".into();
    assert!(fx.store.update(&custom).await.unwrap());
    assert_eq!(listed(&fx, "int_c").await, []);
}

async fn moving_a_custom_url_keeps_only_the_restrictions(fx: Fixture) {
    let mut custom = integration("int_c", IntegrationLayer::Org, None, None, "custom");
    custom.catalog_entry_id = None;
    fx.store.create(&custom).await.unwrap();
    let settings = [
        ("create_issue", Some(ToolPolicy::Allow)),
        ("merge", Some(ToolPolicy::Ask)),
        ("delete_repo", Some(ToolPolicy::Block)),
    ];
    set(&fx, "int_c", None, &settings).await;
    custom.connect_url = "https://other.example.com/mcp".into();
    assert!(fx.store.update(&custom).await.unwrap());

    assert_eq!(
        policies(&fx, "int_c").await,
        sorted(vec![
            row("int_c", None, "merge", ToolPolicy::Ask),
            row("int_c", None, "delete_repo", ToolPolicy::Block),
        ])
    );
}

macro_rules! contract_tests {
    ($mod_name:ident, $ctor:expr) => {
        mod $mod_name {
            use super::*;

            #[tokio::test]
            async fn t_set_and_clear() {
                an_update_sets_and_clears_only_the_named_tools($ctor).await;
            }
            #[tokio::test]
            async fn t_space_rows() {
                a_spaces_setting_is_kept_apart_from_the_integrations_own($ctor).await;
            }
            #[tokio::test]
            async fn t_applicable() {
                applicable_policies_are_the_own_rows_and_that_spaces($ctor).await;
            }
            #[tokio::test]
            async fn t_space_cannot_allow() {
                a_space_cannot_allow_and_the_whole_update_is_refused($ctor).await;
            }
            #[tokio::test]
            async fn t_requires_integration() {
                policies_need_an_existing_integration($ctor).await;
            }
            #[tokio::test]
            async fn t_updated_at_untouched() {
                a_policy_change_leaves_the_integration_untouched($ctor).await;
            }
            #[tokio::test]
            async fn t_delete_cascades() {
                deleting_the_integration_drops_its_policies_and_tools($ctor).await;
            }
            #[tokio::test]
            async fn t_replace_per_subject() {
                a_listing_replaces_only_that_subjects_tools($ctor).await;
            }
            #[tokio::test]
            async fn t_union() {
                the_union_has_each_tool_once_newest_description_cautious_read_only($ctor).await;
            }
            #[tokio::test]
            async fn t_duplicate_names() {
                a_name_listed_twice_by_one_server_is_stored_once($ctor).await;
            }
            #[tokio::test]
            async fn t_listing_requires_integration() {
                a_listing_needs_an_existing_integration($ctor).await;
            }
            #[tokio::test]
            async fn t_url_move_drops_allow() {
                moving_a_custom_url_keeps_only_the_restrictions($ctor).await;
            }
            #[tokio::test]
            async fn t_url_move_drops_tools() {
                moving_a_custom_url_forgets_the_old_hosts_tools($ctor).await;
            }
        }
    };
}

contract_tests!(sqlite_impl, sqlite().await);
contract_tests!(memory_impl, memory());

// -- SQLite only: the in-memory store has no spaces or users to delete --

async fn execute(fx: &Fixture, sql: &'static str) {
    let pool = fx.layer.as_ref().unwrap().pool();
    sqlx::query(sql).execute(pool).await.unwrap();
}

#[tokio::test]
async fn sqlite_deleting_a_space_drops_its_policies_only() {
    let fx = seeded(sqlite().await).await;
    set(&fx, "int_1", None, &[("a", Some(ToolPolicy::Allow))]).await;
    set(&fx, "int_1", Some(&eng()), &[("a", Some(ToolPolicy::Ask))]).await;

    execute(&fx, "DELETE FROM spaces WHERE id = 'sp_eng'").await;

    assert_eq!(
        policies(&fx, "int_1").await,
        [row("int_1", None, "a", ToolPolicy::Allow)]
    );
}

#[tokio::test]
async fn sqlite_deleting_a_user_drops_their_listing() {
    let fx = seeded(sqlite().await).await;
    replace(&fx, "int_1", Some("usr_1"), &[tool("mine")], 1).await;
    replace(&fx, "int_1", None, &[tool("shared")], 1).await;

    execute(&fx, "DELETE FROM users WHERE id = 'usr_1'").await;

    assert_eq!(names(&fx, "int_1").await, ["shared"]);
}

#[tokio::test]
async fn sqlite_an_update_that_fails_midway_changes_nothing() {
    let fx = seeded(sqlite().await).await;
    execute(
        &fx,
        "CREATE TRIGGER fail_on_boom BEFORE INSERT ON integration_tool_policies
         WHEN NEW.tool_name = 'boom' BEGIN SELECT RAISE(ABORT, 'boom'); END",
    )
    .await;

    let update = changes(&[
        ("a", Some(ToolPolicy::Block)),
        ("boom", Some(ToolPolicy::Ask)),
    ]);
    let result = fx
        .tools
        .update_policies("int_1", None, &update, at(1))
        .await;

    assert!(result.is_err());
    assert_eq!(policies(&fx, "int_1").await, []);
}
