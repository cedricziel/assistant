//! `ChannelRunner::run` driving real turns through a recording adapter.

use std::pin::Pin;
use std::sync::Mutex;
use std::time::Duration;

use assistant_core::types::conversation::ChannelType;
use assistant_core::{Attachment, ChannelAdapter, ChannelContent, ChannelMessage, ChannelUser};
use futures::{Stream, StreamExt};
use tokio::sync::Notify;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::*;
use crate::channel_runner::ChannelRunner;

/// Streams two messages of one conversation and records the lifecycle hooks.
///
/// The first turn stays in `on_turn_start` until the second message has been
/// received, then leaves the second turn time to start early if nothing stops it.
#[derive(Default)]
struct TwoMessages {
    events: Mutex<Vec<&'static str>>,
    second_received: Notify,
    second_started: Notify,
    finished: Notify,
}

impl TwoMessages {
    /// Record `event` and return how often it has happened.
    fn record(&self, event: &'static str) -> usize {
        let mut events = self.events.lock().unwrap();
        events.push(event);
        events.iter().filter(|e| **e == event).count()
    }

    fn message(text: &str) -> ChannelMessage {
        ChannelMessage {
            channel_type: ChannelType::Slack,
            platform_message_id: None,
            sender: ChannelUser {
                platform_id: "C1/ts1".into(),
                display_name: None,
            },
            content: ChannelContent::Text(text.into()),
            thread_id: None,
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        }
    }
}

#[async_trait]
impl ChannelAdapter for TwoMessages {
    fn name(&self) -> &str {
        "two-messages"
    }

    fn channel_type(&self) -> ChannelType {
        ChannelType::Slack
    }

    async fn start(
        &self,
    ) -> anyhow::Result<Pin<Box<dyn Stream<Item = ChannelMessage> + Send + 'static>>> {
        let messages = [Self::message("one"), Self::message("two")];
        Ok(Box::pin(
            futures::stream::iter(messages).chain(futures::stream::pending()),
        ))
    }

    async fn send(&self, _user: &ChannelUser, _content: ChannelContent) -> anyhow::Result<()> {
        Ok(())
    }

    async fn stop(&self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn on_message_received(&self, _msg: &ChannelMessage) -> anyhow::Result<()> {
        if self.record("received") == 2 {
            self.second_received.notify_one();
        }
        Ok(())
    }

    async fn on_turn_start(&self, _user: &ChannelUser, _conv_id: Uuid) -> anyhow::Result<()> {
        if self.record("started") == 2 {
            self.second_started.notify_one();
        } else {
            self.second_received.notified().await;
            let _ = timeout(Duration::from_millis(200), self.second_started.notified()).await;
        }
        Ok(())
    }

    async fn on_turn_success(
        &self,
        _user: &ChannelUser,
        _answer: &str,
        _attachments: &[Attachment],
    ) -> anyhow::Result<()> {
        if self.record("finished") == 2 {
            self.finished.notify_one();
        }
        Ok(())
    }
}

#[tokio::test]
async fn a_message_is_acknowledged_at_once_but_its_turn_waits_for_the_running_one() {
    let server = MockServer::start().await;
    mount_answer(&server, "ok").await;
    let (orchestrator, _storage) = build(&server.uri()).await;
    let adapter = Arc::new(TwoMessages::default());
    let shutdown = CancellationToken::new();
    let runner = ChannelRunner::new(adapter.clone(), orchestrator).with_shutdown(shutdown.clone());
    let running = tokio::spawn(runner.run());

    timeout(Duration::from_secs(20), adapter.finished.notified())
        .await
        .expect("both turns finish; the second message is acknowledged during the first turn");
    shutdown.cancel();
    running.await.unwrap().unwrap();

    let events = adapter.events.lock().unwrap();
    let turns: Vec<_> = events.iter().filter(|e| **e != "received").collect();
    assert_eq!(
        turns,
        [&"started", &"finished", &"started", &"finished"],
        "turns of one conversation must not overlap"
    );
}
