//! Scheduled skill self-improvement.
//!
//! Registers a cron task whose turn asks the assistant to analyze its skills
//! and propose refinements. Proposals wait for `/review`.

use anyhow::Result;
use tracing::{info, warn};

use assistant_core::types::features::LearningConfig;
use assistant_storage::{ScheduledTaskStore, StorageLayer, TaskChanges};

use crate::scheduler::compute_next_run;

/// Well-known name for the skill improvement scheduled task.
const TASK_NAME: &str = "skill-self-improve";

/// Make the saved improvement task match `config`: present with a next run
/// when learning is on, absent when it is off. Called at startup.
pub async fn sync_improvement_task(
    storage: &StorageLayer,
    agent_id: &str,
    config: &LearningConfig,
) -> Result<()> {
    let task_store = storage.scheduled_task_store_for_agent(agent_id);
    let saved = task_store.find_by_name(TASK_NAME).await?;
    if !config.enabled {
        if let Some(task) = saved {
            task_store.delete(task.id).await?;
            info!("Removed the skill improvement task because learning is off");
        }
        return Ok(());
    }
    if let Some(task) = saved {
        // Earlier versions saved 5-field schedules without a next run.
        if task.enabled && task.next_run.is_none() {
            let changes = TaskChanges {
                next_run: compute_next_run(&task.cron_expr),
                ..TaskChanges::default()
            };
            task_store.update(task.id, &changes).await?;
        }
        return Ok(());
    }

    // The prompt instructs the assistant to run self-analysis on all skills.
    let prompt = "Run the skill self-improvement cycle: analyze all skills with sufficient \
                  execution data, identify underperforming ones, and generate refinements. \
                  Use the skill tool with an `analyze` operation for each candidate skill."
        .to_string();

    let cron_expr = &config.improvement_cron;

    let next_run = compute_next_run(cron_expr);
    if next_run.is_none() {
        warn!(cron = %cron_expr, "Skill improvement will not run: invalid `improvement_cron`");
    }

    task_store
        .insert(TASK_NAME, cron_expr, &prompt, false, next_run)
        .await?;

    info!(
        cron = %cron_expr,
        "Registered skill improvement scheduled task"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use assistant_storage::ScheduledTask;

    use super::*;

    #[tokio::test]
    async fn test_sync_improvement_task_creates_task() {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        let config = learning_on();

        sync_improvement_task(&storage, "test-agent", &config)
            .await
            .unwrap();

        let task_store = storage.scheduled_task_store_for_agent("test-agent");
        let task = task_store.find_by_name(TASK_NAME).await.unwrap();
        assert!(task.is_some(), "task should be registered");
        assert_eq!(task.unwrap().cron_expr, config.improvement_cron);
    }

    fn learning_on() -> LearningConfig {
        LearningConfig {
            enabled: true,
            ..LearningConfig::default()
        }
    }

    async fn saved_task(storage: &StorageLayer) -> Option<ScheduledTask> {
        let store = storage.scheduled_task_store_for_agent("test-agent");
        store.find_by_name(TASK_NAME).await.unwrap()
    }

    #[tokio::test]
    async fn the_default_schedule_gives_the_task_a_next_run() {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        sync_improvement_task(&storage, "test-agent", &learning_on())
            .await
            .unwrap();
        assert!(saved_task(&storage).await.unwrap().next_run > Some(Utc::now()));
    }

    #[tokio::test]
    async fn a_task_saved_without_a_next_run_is_repaired() {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        storage
            .scheduled_task_store_for_agent("test-agent")
            .insert(TASK_NAME, "0 */6 * * *", "p", false, None)
            .await
            .unwrap();
        sync_improvement_task(&storage, "test-agent", &learning_on())
            .await
            .unwrap();
        assert!(saved_task(&storage).await.unwrap().next_run > Some(Utc::now()));
    }

    #[tokio::test]
    async fn turning_learning_off_removes_the_task() {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        sync_improvement_task(&storage, "test-agent", &learning_on())
            .await
            .unwrap();
        let off = LearningConfig {
            enabled: false,
            ..LearningConfig::default()
        };
        sync_improvement_task(&storage, "test-agent", &off)
            .await
            .unwrap();
        assert!(saved_task(&storage).await.is_none());
    }

    #[tokio::test]
    async fn test_sync_improvement_task_idempotent() {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        let config = learning_on();

        sync_improvement_task(&storage, "test-agent", &config)
            .await
            .unwrap();
        sync_improvement_task(&storage, "test-agent", &config)
            .await
            .unwrap();

        let task_store = storage.scheduled_task_store_for_agent("test-agent");
        let all = task_store.list_all().await.unwrap();
        let count = all.iter().filter(|t| t.name == TASK_NAME).count();
        assert_eq!(count, 1, "should not create duplicates");
    }
}
