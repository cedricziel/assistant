//! Contract tests for [`ScheduledTaskStore`].

use assistant_storage::{
    InMemoryScheduledTaskStore, ScheduledTaskStore, SqliteScheduledTaskStore, StorageLayer,
    TaskChanges,
};
use chrono::{Duration, Utc};
use uuid::Uuid;

async fn sqlite() -> Box<dyn ScheduledTaskStore> {
    let storage = StorageLayer::new_in_memory().await.unwrap();
    Box::new(SqliteScheduledTaskStore::new(storage.pool))
}

fn memory() -> Box<dyn ScheduledTaskStore> {
    Box::new(InMemoryScheduledTaskStore::new())
}

async fn disable(store: &dyn ScheduledTaskStore, id: Uuid) {
    let changes = TaskChanges {
        enabled: Some(false),
        ..TaskChanges::default()
    };
    assert!(store.update(id, &changes).await.unwrap());
}

async fn insert_and_list(store: Box<dyn ScheduledTaskStore>) {
    let next = Utc::now() + Duration::hours(1);
    let id = store
        .insert("daily", "0 0 9 * * *", "do thing", false, Some(next))
        .await
        .unwrap();
    let tasks = store.list_all().await.unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].name, "daily");
    assert_eq!(tasks[0].id, id);
    assert_eq!(tasks[0].cron_expr, "0 0 9 * * *");
    assert_eq!(tasks[0].prompt, "do thing");
    assert!(tasks[0].enabled);
    assert!(!tasks[0].once);
    assert!(tasks[0].last_run.is_none());
}

async fn insert_persists_the_once_flag(store: Box<dyn ScheduledTaskStore>) {
    store.insert("t", "", "p", true, None).await.unwrap();
    assert!(store.list_all().await.unwrap()[0].once);
}

async fn due_tasks_only_returns_overdue(store: Box<dyn ScheduledTaskStore>) {
    let past = Utc::now() - Duration::hours(1);
    let future = Utc::now() + Duration::hours(1);
    store
        .insert("overdue", "*", "p", false, Some(past))
        .await
        .unwrap();
    store
        .insert("future", "*", "p", false, Some(future))
        .await
        .unwrap();
    let due = store.due_tasks(Utc::now()).await.unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].name, "overdue");
}

async fn due_tasks_excludes_disabled(store: Box<dyn ScheduledTaskStore>) {
    let past = Utc::now() - Duration::hours(1);
    let id = store
        .insert("t", "*", "p", false, Some(past))
        .await
        .unwrap();
    disable(store.as_ref(), id).await;
    assert!(store.due_tasks(Utc::now()).await.unwrap().is_empty());
}

async fn delete_removes(store: Box<dyn ScheduledTaskStore>) {
    let id = store.insert("t", "*", "p", false, None).await.unwrap();
    assert!(store.delete(id).await.unwrap());
    assert!(store.list_all().await.unwrap().is_empty());
    assert!(!store.delete(id).await.unwrap(), "the row is gone");
}

async fn find_by_name_case_insensitive(store: Box<dyn ScheduledTaskStore>) {
    store
        .insert("DailyReport", "*", "p", false, None)
        .await
        .unwrap();
    assert!(store.find_by_name("dailyreport").await.unwrap().is_some());
    assert!(store.find_by_name("DAILYREPORT").await.unwrap().is_some());
    assert!(store.find_by_name("other").await.unwrap().is_none());
}

async fn record_run_sets_the_next_run(store: Box<dyn ScheduledTaskStore>) {
    let now = Utc::now();
    let id = store.insert("t", "*", "p", false, Some(now)).await.unwrap();
    let next = now + Duration::hours(1);
    store.record_run(id, now, Some(next)).await.unwrap();
    let tasks = store.list_all().await.unwrap();
    assert_eq!(tasks[0].last_run, Some(now));
    assert_eq!(tasks[0].next_run, Some(next));
    assert!(tasks[0].enabled);
}

async fn record_run_without_a_next_run_disables(store: Box<dyn ScheduledTaskStore>) {
    let now = Utc::now();
    let id = store.insert("t", "", "p", true, Some(now)).await.unwrap();
    store.record_run(id, now, None).await.unwrap();
    let tasks = store.list_all().await.unwrap();
    assert_eq!((tasks[0].enabled, tasks[0].next_run), (false, None));
}

async fn record_run_keeps_a_time_set_since_dispatch(store: Box<dyn ScheduledTaskStore>) {
    let now = Utc::now();
    let id = store.insert("t", "", "p", true, Some(now)).await.unwrap();
    let rescheduled = now + Duration::minutes(10);
    let changes = TaskChanges {
        next_run: Some(rescheduled),
        ..TaskChanges::default()
    };
    store.update(id, &changes).await.unwrap();
    store.record_run(id, now, None).await.unwrap();
    let tasks = store.list_all().await.unwrap();
    assert_eq!(tasks[0].last_run, Some(now));
    assert_eq!(
        (tasks[0].enabled, tasks[0].next_run),
        (true, Some(rescheduled))
    );
}

async fn update_changes_only_the_given_fields(store: Box<dyn ScheduledTaskStore>) {
    let next = Utc::now() + Duration::hours(1);
    let id = store
        .insert("t", "0 0 9 * * *", "p", false, Some(next))
        .await
        .unwrap();
    disable(store.as_ref(), id).await;
    let changes = TaskChanges {
        prompt: Some("new".into()),
        ..TaskChanges::default()
    };
    assert!(store.update(id, &changes).await.unwrap());
    let task = store.list_all().await.unwrap().remove(0);
    assert_eq!(
        (
            task.name.as_str(),
            task.cron_expr.as_str(),
            task.prompt.as_str()
        ),
        ("t", "0 0 9 * * *", "new")
    );
    assert_eq!(
        (task.enabled, task.once, task.next_run),
        (false, false, Some(next))
    );
}

async fn update_saves_the_editable_fields(store: Box<dyn ScheduledTaskStore>) {
    let id = store
        .insert("t", "0 0 9 * * *", "p", false, None)
        .await
        .unwrap();
    store.insert("other", "*", "p", false, None).await.unwrap();
    let next = Utc::now() + Duration::hours(1);
    let changes = TaskChanges {
        name: Some("renamed".into()),
        cron_expr: Some(String::new()),
        prompt: Some("new".into()),
        enabled: Some(false),
        once: Some(true),
        next_run: Some(next),
    };
    assert!(store.update(id, &changes).await.unwrap());

    let tasks = store.list_all().await.unwrap();
    let saved = tasks.iter().find(|t| t.id == id).unwrap();
    assert_eq!(
        (
            saved.name.as_str(),
            saved.cron_expr.as_str(),
            saved.prompt.as_str()
        ),
        ("renamed", "", "new")
    );
    assert!(!saved.enabled && saved.once);
    assert_eq!(saved.next_run, Some(next));
    assert!(
        tasks.iter().any(|t| t.name == "other" && t.enabled),
        "other tasks are untouched"
    );
}

async fn update_reports_a_missing_task(store: Box<dyn ScheduledTaskStore>) {
    let id = store.insert("t", "*", "p", false, None).await.unwrap();
    store.delete(id).await.unwrap();
    assert!(!store.update(id, &TaskChanges::default()).await.unwrap());
    assert!(store.list_all().await.unwrap().is_empty());
}

macro_rules! contract_tests {
    ($name:ident, $ctor:expr) => {
        mod $name {
            use super::*;

            #[tokio::test]
            async fn t_insert_and_list() {
                insert_and_list($ctor).await;
            }

            #[tokio::test]
            async fn t_insert_persists_the_once_flag() {
                insert_persists_the_once_flag($ctor).await;
            }

            #[tokio::test]
            async fn t_due_tasks_only_returns_overdue() {
                due_tasks_only_returns_overdue($ctor).await;
            }

            #[tokio::test]
            async fn t_due_tasks_excludes_disabled() {
                due_tasks_excludes_disabled($ctor).await;
            }

            #[tokio::test]
            async fn t_delete_removes() {
                delete_removes($ctor).await;
            }

            #[tokio::test]
            async fn t_find_by_name_case_insensitive() {
                find_by_name_case_insensitive($ctor).await;
            }

            #[tokio::test]
            async fn t_record_run_sets_the_next_run() {
                record_run_sets_the_next_run($ctor).await;
            }

            #[tokio::test]
            async fn t_record_run_without_a_next_run_disables() {
                record_run_without_a_next_run_disables($ctor).await;
            }

            #[tokio::test]
            async fn t_record_run_keeps_a_time_set_since_dispatch() {
                record_run_keeps_a_time_set_since_dispatch($ctor).await;
            }

            #[tokio::test]
            async fn t_update_changes_only_the_given_fields() {
                update_changes_only_the_given_fields($ctor).await;
            }

            #[tokio::test]
            async fn t_update_saves_the_editable_fields() {
                update_saves_the_editable_fields($ctor).await;
            }

            #[tokio::test]
            async fn t_update_reports_a_missing_task() {
                update_reports_a_missing_task($ctor).await;
            }
        }
    };
}

contract_tests!(sqlite_impl, sqlite().await);
contract_tests!(memory_impl, memory());
