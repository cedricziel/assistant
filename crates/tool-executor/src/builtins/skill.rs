//! Builtin handler for the `skill` tool: list skills, load their
//! instructions, and propose improvements to them.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use assistant_core::types::conversation::ExecutionContext;
use assistant_core::{LlmProvider, ToolHandler, ToolOutput};
use assistant_storage::{SkillRegistry, SkillStatsProvider, StorageLayer};

use super::operations::{self, Report};
use super::self_analyze::SelfAnalysis;

pub struct SkillHandler {
    registry: Arc<SkillRegistry>,
    analysis: SelfAnalysis,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Operation {
    List {},
    Load { name: String },
    Analyze { name: String, window: Option<i64> },
}

impl SkillHandler {
    pub fn new(
        storage: Arc<StorageLayer>,
        llm: Arc<dyn LlmProvider>,
        registry: Arc<SkillRegistry>,
        stats_provider: Arc<dyn SkillStatsProvider>,
    ) -> Self {
        Self {
            registry: registry.clone(),
            analysis: SelfAnalysis::new(storage, llm, registry, stats_provider),
        }
    }

    async fn load(&self, name: &str) -> Result<String, String> {
        match self.registry.get(name).await {
            Some(skill) if skill.body.is_empty() => {
                Err(format!("Skill '{name}' has no body text."))
            }
            Some(skill) => Ok(skill.body),
            None => Err(format!("Skill '{name}' not found in registry.")),
        }
    }

    /// Run one operation. The error is for the model.
    async fn apply(&self, operation: &Operation) -> Result<String, String> {
        match operation {
            Operation::List {} => Ok(super::list_skills::table(&self.registry).await),
            Operation::Load { name } => self.load(name).await,
            Operation::Analyze { name, window } => self.analysis.run(name, *window).await,
        }
    }
}

#[async_trait]
impl ToolHandler for SkillHandler {
    fn name(&self) -> &str {
        "skill"
    }

    fn description(&self) -> &str {
        "Work with skills, which are instructions for specific tasks. One call takes several \
         operations; each succeeds or fails on its own. list: names and descriptions of all skills. load: a skill's full \
         instructions. analyze: review a skill's past executions and queue an improved version \
         for /review."
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "operations": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": operations::MAX_OPERATIONS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "action": {"type": "string", "enum": ["list", "load", "analyze"]},
                            "name": {"type": "string", "description": "load, analyze: skill name (kebab-case)"},
                            "window": {"type": "integer", "minimum": 1, "description": "analyze: number of most recent executions to use (default: 50)"}
                        },
                        "required": ["action"]
                    }
                }
            },
            "required": ["operations"]
        })
    }

    fn is_mutating(&self) -> bool {
        true
    }

    async fn run(
        &self,
        params: HashMap<String, Value>,
        _ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let operations: Vec<Operation> = match operations::parse(params) {
            Ok(operations) => operations,
            Err(message) => return Ok(ToolOutput::error(message)),
        };
        let mut report = Report::new(operations.len());
        let mut loaded = None;
        for operation in &operations {
            let result = self.apply(operation).await;
            if let (Operation::Load { name }, Ok(_)) = (operation, &result) {
                loaded = Some(name);
            }
            report.push(result);
        }
        let output = report.into_output();
        // The orchestrator attributes the turn's next calls to this skill.
        Ok(match loaded {
            Some(name) => output.with_data(json!({"loaded_skill": name})),
            None => output,
        })
    }
}
