//! Scheduled skill self-improvement.
//!
//! Registers a cron task whose turn asks the assistant to analyze its skills
//! and propose refinements. Proposals wait for `/review`.

use std::str::FromStr;

use anyhow::Result;
use chrono::Utc;
use tracing::{debug, info};

use assistant_core::types::features::LearningConfig;
use assistant_storage::{ScheduledTaskStore, StorageLayer};

/// Well-known name for the skill improvement scheduled task.
const TASK_NAME: &str = "skill-self-improve";

/// Register the improvement scheduled task if it doesn't already exist.
///
/// Called at startup when `learning.enabled = true`.
pub async fn register_improvement_task(
    storage: &StorageLayer,
    agent_id: &str,
    config: &LearningConfig,
) -> Result<()> {
    let task_store = storage.scheduled_task_store_for_agent(agent_id);
    if task_store.find_by_name(TASK_NAME).await?.is_some() {
        debug!("Skill improvement task already registered");
        return Ok(());
    }

    // The prompt instructs the assistant to run self-analysis on all skills.
    let prompt = "Run the skill self-improvement cycle: analyze all skills with sufficient \
                  execution data, identify underperforming ones, and generate refinements. \
                  Use the skill tool with an `analyze` operation for each candidate skill."
        .to_string();

    let cron_expr = &config.improvement_cron;

    // Calculate first run time from cron expression.
    let next_run = cron::Schedule::from_str(cron_expr)
        .ok()
        .and_then(|s| s.upcoming(Utc).next());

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
    use super::*;

    #[tokio::test]
    async fn test_register_improvement_task_creates_task() {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        let config = LearningConfig::default();

        register_improvement_task(&storage, "test-agent", &config)
            .await
            .unwrap();

        let task_store = storage.scheduled_task_store_for_agent("test-agent");
        let task = task_store.find_by_name(TASK_NAME).await.unwrap();
        assert!(task.is_some(), "task should be registered");
        assert_eq!(task.unwrap().cron_expr, config.improvement_cron);
    }

    #[tokio::test]
    async fn test_register_improvement_task_idempotent() {
        let storage = StorageLayer::new_in_memory().await.unwrap();
        let config = LearningConfig::default();

        register_improvement_task(&storage, "test-agent", &config)
            .await
            .unwrap();
        register_improvement_task(&storage, "test-agent", &config)
            .await
            .unwrap();

        let task_store = storage.scheduled_task_store_for_agent("test-agent");
        let all = task_store.list_all().await.unwrap();
        let count = all.iter().filter(|t| t.name == TASK_NAME).count();
        assert_eq!(count, 1, "should not create duplicates");
    }
}
