//! Telemetry for user feedback on assistant replies.
//!
//! The web API reports each stored or cleared vote to a
//! [`FeedbackTelemetrySink`]. The production sink exports a
//! `gen_ai.evaluation.result` log record and increments
//! `assistant.feedback.count`; tests substitute a recording sink.

use anyhow::Result;

use crate::metrics::MetricsRecorder;
use crate::otel_spans::{FeedbackLabel, FeedbackTelemetry, record_user_feedback};

/// Receives one event per stored or cleared vote.
///
/// A failing sink must never fail the request that triggered it; callers log
/// the error and carry on.
pub trait FeedbackTelemetrySink: Send + Sync {
    fn record(&self, feedback: &FeedbackTelemetry) -> Result<()>;
}

/// Exports feedback over OTLP: a span-parented log record plus a counter.
pub struct OtelFeedbackTelemetrySink {
    metrics: MetricsRecorder,
}

impl OtelFeedbackTelemetrySink {
    /// Build the sink on the global meter provider.
    pub fn new() -> Self {
        Self::with_metrics(MetricsRecorder::new())
    }

    pub fn with_metrics(metrics: MetricsRecorder) -> Self {
        Self { metrics }
    }
}

impl Default for OtelFeedbackTelemetrySink {
    fn default() -> Self {
        Self::new()
    }
}

impl FeedbackTelemetrySink for OtelFeedbackTelemetrySink {
    fn record(&self, feedback: &FeedbackTelemetry) -> Result<()> {
        record_user_feedback(feedback);
        let rating = match feedback.label {
            FeedbackLabel::Positive => "positive",
            FeedbackLabel::Negative => "negative",
            FeedbackLabel::Cleared => "cleared",
        };
        self.metrics.record_feedback(&feedback.agent_id, rating);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::metrics::tests::feedback_points;

    #[test]
    fn otel_sink_counts_each_label_as_its_own_rating() {
        let points = feedback_points(|metrics| {
            let sink = OtelFeedbackTelemetrySink::with_metrics(metrics);
            for label in [
                FeedbackLabel::Positive,
                FeedbackLabel::Negative,
                FeedbackLabel::Cleared,
            ] {
                sink.record(&FeedbackTelemetry {
                    label,
                    conversation_id: Uuid::nil(),
                    agent_id: "default".into(),
                    message_id: Uuid::nil(),
                    has_comment: false,
                    traceparent: None,
                })
                .unwrap();
            }
        });
        let ratings: Vec<_> = points
            .iter()
            .map(|(rating, _, count)| (rating.as_deref(), *count))
            .collect();
        assert_eq!(
            ratings,
            [
                (Some("cleared"), 1),
                (Some("negative"), 1),
                (Some("positive"), 1)
            ]
        );
    }
}
