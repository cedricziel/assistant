//! Analysis behind the `skill` tool's `analyze` action.
//!
//! Queries the `SkillStatsProvider` for statistics on a given skill, sends those stats
//! along with the current SKILL.md body to the LLM, and stores the resulting
//! improved SKILL.md as a pending refinement proposal.

use std::sync::Arc;

use assistant_core::{ChatHistoryMessage, ChatRole, LlmProvider, LlmResponse};
use assistant_storage::{RefinementsStore, SkillRegistry, SkillStatsProvider, StorageLayer};
use tracing::{debug, warn};

const DEFAULT_WINDOW: i64 = 50;

pub(super) struct SelfAnalysis {
    storage: Arc<StorageLayer>,
    llm: Arc<dyn LlmProvider>,
    registry: Arc<SkillRegistry>,
    stats_provider: Arc<dyn SkillStatsProvider>,
}

impl SelfAnalysis {
    pub(super) fn new(
        storage: Arc<StorageLayer>,
        llm: Arc<dyn LlmProvider>,
        registry: Arc<SkillRegistry>,
        stats_provider: Arc<dyn SkillStatsProvider>,
    ) -> Self {
        Self {
            storage,
            llm,
            registry,
            stats_provider,
        }
    }

    /// Analyze the last `window` executions of a skill and queue an improved
    /// version of it. Returns a summary for the model.
    pub(super) async fn run(
        &self,
        skill_name: &str,
        window: Option<i64>,
    ) -> Result<String, String> {
        let window = window.unwrap_or(DEFAULT_WINDOW);

        // Fetch aggregate stats via the configured SkillStatsProvider.
        let stats = match self
            .stats_provider
            .stats_for_active_skill(skill_name, window)
            .await
        {
            Ok(s) => s,
            Err(e) => {
                return Err(format!(
                    "Failed to fetch skill stats for '{}': {}",
                    skill_name, e
                ));
            }
        };

        // Format summary for the user
        let mut lines: Vec<String> = Vec::new();
        lines.push(format!("Self-analysis for skill: {}", skill_name));
        lines.push(format!(
            "Analysis window: {} most-recent executions",
            window
        ));
        lines.push(String::new());
        lines.push(format!("  Total executions : {}", stats.total));
        lines.push(format!("  Successes        : {}", stats.success_count));
        lines.push(format!("  Failures         : {}", stats.error_count));

        if stats.total > 0 {
            let success_rate = (stats.success_count as f64 / stats.total as f64) * 100.0;
            lines.push(format!("  Success rate     : {:.1}%", success_rate));
        }

        lines.push(format!(
            "  Avg duration     : {:.1} ms",
            stats.avg_duration_ms
        ));

        let has_token_data = stats.total_input_tokens > 0 || stats.total_output_tokens > 0;
        if has_token_data {
            lines.push(format!("  Total input tok  : {}", stats.total_input_tokens));
            lines.push(format!(
                "  Total output tok : {}",
                stats.total_output_tokens
            ));
            lines.push(format!(
                "  Total tokens     : {}",
                stats.total_input_tokens + stats.total_output_tokens
            ));
        }

        if !stats.common_errors.is_empty() {
            lines.push(String::new());
            lines.push("  Most common errors:".to_string());
            for err in &stats.common_errors {
                lines.push(format!("    - {}", err));
            }
        }

        if stats.total == 0 {
            lines.push(String::new());
            lines.push(format!(
                "No execution history found for '{}'. Run the skill a few times first.",
                skill_name
            ));
            return Ok(lines.join("\n"));
        }

        // Look up the current SKILL.md body from the registry
        let current_body = if let Some(def) = self.registry.get(skill_name).await {
            def.body.clone()
        } else {
            String::new()
        };

        // Build a self-improvement prompt and ask the LLM for a better SKILL.md
        debug!(skill = %skill_name, "Requesting LLM-generated skill refinement");

        let system_prompt = "You are an expert at writing clear, precise AI skill instructions. \
            You will receive execution statistics (including token usage when available) and the \
            current SKILL.md body for a skill. \
            Respond with an improved SKILL.md body (the Markdown section only, without frontmatter) \
            that would help the AI use this skill more effectively, avoid past errors, and \
            optimize token consumption where possible. \
            Be concise and actionable.";

        let error_summary = if stats.common_errors.is_empty() {
            "None observed.".to_string()
        } else {
            stats.common_errors.join("; ")
        };

        let token_section = if has_token_data {
            format!(
                "\n- Total input tokens: {}\n- Total output tokens: {}\n- Total tokens: {}",
                stats.total_input_tokens,
                stats.total_output_tokens,
                stats.total_input_tokens + stats.total_output_tokens,
            )
        } else {
            String::new()
        };

        let user_prompt = format!(
            "Skill: {}\n\nExecution statistics (last {} runs):\n\
            - Total: {}\n- Successes: {}\n- Failures: {}\n\
            - Avg duration: {:.1} ms\n- Common errors: {}{}\n\n\
            Current SKILL.md instructions:\n---\n{}\n---\n\n\
            Please write an improved version of the instructions section only.",
            skill_name,
            window,
            stats.total,
            stats.success_count,
            stats.error_count,
            stats.avg_duration_ms,
            error_summary,
            token_section,
            current_body,
        );

        let sub_history = vec![ChatHistoryMessage::Text {
            role: ChatRole::User,
            content: user_prompt,
        }];

        let proposed_skill_md = match self.llm.chat(system_prompt, &sub_history, &[]).await {
            Ok(LlmResponse::FinalAnswer(text, _meta)) => text,
            Ok(LlmResponse::Thinking(text, _meta)) => text,
            Ok(LlmResponse::ToolCalls(resp)) => {
                let names: Vec<&str> = resp.items.iter().map(|c| c.name.as_str()).collect();
                warn!(
                    skill = %skill_name,
                    tools = %names.join(", "),
                    "LLM returned tool calls during skill analysis; using fallback"
                );
                format!(
                    "# {}\n\n(LLM returned tool calls instead of text. Run the analysis again.)",
                    skill_name
                )
            }
            Err(e) => {
                warn!(skill = %skill_name, err = %e, "LLM call failed during skill analysis");
                return Err(format!(
                    "LLM call failed while generating improvement proposal: {e}"
                ));
            }
        };

        let rationale = if has_token_data {
            format!(
                "Automated analysis: {} total executions, {} errors, {:.1}ms avg, \
                {} total tokens ({} in / {} out). LLM-generated improvement proposal.",
                stats.total,
                stats.error_count,
                stats.avg_duration_ms,
                stats.total_input_tokens + stats.total_output_tokens,
                stats.total_input_tokens,
                stats.total_output_tokens,
            )
        } else {
            format!(
                "Automated analysis: {} total executions, {} errors, {:.1}ms avg. \
                LLM-generated improvement proposal.",
                stats.total, stats.error_count, stats.avg_duration_ms
            )
        };

        let refinement_id = self
            .storage
            .refinements_store()
            .insert(skill_name, &proposed_skill_md, &rationale)
            .await
            .map_err(|e| e.to_string())?;

        lines.push(String::new());
        lines.push(format!(
            "Refinement proposal generated (id: {}).",
            refinement_id
        ));
        lines.push("Run '/review' in the CLI to inspect and apply it.".to_string());

        Ok(lines.join("\n"))
    }
}
