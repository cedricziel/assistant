//! MCP server handler backed by the assistant's tool, skill and orchestration facades.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelTaskParams,
    CompleteRequestParams, CompleteResult, ContentBlock, CreateTaskResult, GetPromptRequestParams,
    GetPromptResponse, GetTaskParams, GetTaskResult, Implementation, ListPromptsResult,
    ListResourceTemplatesResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProgressNotificationParam, ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse,
    ServerCapabilities, ServerConfig, SubscriptionFilter, Tool,
};
use rmcp::service::{NotificationContext, RequestContext, SubscriptionContext};
use rmcp::task_manager::TaskExit;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};
use tracing::{debug, warn};
use uuid::Uuid;

use assistant_core::permission::{PermissionPolicy, PermissionRequest};
use assistant_core::tool::ToolDispatcher;
use assistant_core::types::conversation::{ExecutionContext, Interface};
use assistant_runtime::OrchestrationEngine;
use assistant_storage::{SkillCatalog, SkillRegistry};
use assistant_tool_executor::install_skill_from_source;

use crate::identity::{Caller, resolve_caller};
use crate::listeners::ListChangeListeners;
use crate::tasks::TaskStore;
use crate::{prompts, resources};

const RUN_PROMPT: &str = "run-prompt";
const INSTALL_SKILL: &str = "install-skill";

/// Revisions this server implements, oldest first. Pinned rather than taken from
/// rmcp's known set so a rmcp upgrade cannot silently advertise older revisions.
pub(crate) const SUPPORTED_VERSIONS: &[ProtocolVersion] =
    &[ProtocolVersion::V_2025_11_25, ProtocolVersion::V_2026_07_28];

/// Serves the assistant's tools and skills to MCP clients.
///
/// Every `tools/call` is authorized by the permission policy; MCP callers
/// cannot be prompted, so calls the policy leaves undecided are refused.
#[derive(Clone)]
pub struct AssistantMcpServer {
    catalog: Arc<dyn SkillCatalog>,
    executor: Arc<dyn ToolDispatcher>,
    orchestrator: Arc<dyn OrchestrationEngine>,
    policy: PermissionPolicy,
    user_skills_dir: PathBuf,
    install_registry: Option<Arc<SkillRegistry>>,
    listeners: ListChangeListeners,
    tasks: TaskStore,
}

impl AssistantMcpServer {
    /// Builds a server that tells `listeners` when installed skills change and
    /// registers its own listening sessions with them, and keeps its
    /// `run-prompt` tasks in `tasks`.
    pub fn new(
        orchestrator: Arc<dyn OrchestrationEngine>,
        executor: Arc<dyn ToolDispatcher>,
        catalog: Arc<dyn SkillCatalog>,
        policy: PermissionPolicy,
        user_skills_dir: PathBuf,
        listeners: ListChangeListeners,
        tasks: TaskStore,
    ) -> Self {
        Self {
            catalog,
            executor,
            orchestrator,
            policy,
            user_skills_dir,
            install_registry: None,
            listeners,
            tasks,
        }
    }

    /// Enables the `install-skill` tool, which writes into `user_skills_dir` and
    /// registers the result in `registry`.
    pub fn with_install_registry(mut self, registry: Arc<SkillRegistry>) -> Self {
        self.install_registry = Some(registry);
        self
    }

    fn tool_list(&self) -> Vec<Tool> {
        let mut tools: Vec<Tool> = self
            .executor
            .to_specs()
            .into_iter()
            // An MCP client cannot render a surface.
            .filter(|spec| !spec.requires_rich_client)
            .map(|spec| tool(spec.name, spec.description, spec.params_schema))
            .collect();
        tools.push(tool(
            RUN_PROMPT,
            "Send a prompt through the orchestrator loop (may invoke multiple tools).",
            json!({
                "type": "object",
                "required": ["prompt"],
                "properties": {
                    "prompt": { "type": "string", "description": "The user message to process" }
                }
            }),
        ));
        tools.push(tool(
            INSTALL_SKILL,
            "Install a skill from a local path or GitHub (owner/repo[/path]).",
            json!({
                "type": "object",
                "required": ["source"],
                "properties": {
                    "source": { "type": "string", "description": "Local path or owner/repo[/sub/path]" }
                }
            }),
        ));
        tools
    }

    fn requires_confirmation(&self, tool_name: &str) -> bool {
        tool_name == INSTALL_SKILL
            || self
                .executor
                .to_specs()
                .iter()
                .any(|spec| spec.name == tool_name && spec.requires_confirmation)
    }

    /// Runs one turn. Reports progress at start and completion when the
    /// request carries a progress token, and cancels the turn when the client
    /// cancels the request.
    async fn run_prompt(
        &self,
        caller: &Caller,
        input: &Value,
        context: &RequestContext<RoleServer>,
    ) -> Result<CallToolResult, ErrorData> {
        let prompt = required_str(input, "prompt")?;
        report_progress(context, 0.0, "Turn started").await;
        let request_id = Uuid::new_v4();
        let turn = self.orchestrator.submit_turn_with_request_id(
            &caller.auth,
            request_id,
            prompt,
            Uuid::new_v4(),
            Interface::Mcp,
            None,
        );
        let turn = tokio::select! {
            turn = turn => turn.map_err(|e| {
                warn!(error = %e, "run_prompt failed");
                ErrorData::internal_error(e.to_string(), None)
            })?,
            () = context.ct.cancelled() => {
                self.orchestrator.cancel_turn(request_id).await;
                // rmcp sends nothing for a cancelled request.
                return Err(ErrorData::internal_error("run-prompt was cancelled", None));
            }
        };
        report_progress(context, 1.0, "Turn finished").await;
        Ok(text_result(turn.answer))
    }

    /// Starts one turn as a task, cancelled through the orchestrator when the
    /// client cancels the task.
    async fn spawn_prompt_task(
        &self,
        caller: Caller,
        input: &Value,
    ) -> Result<CreateTaskResult, ErrorData> {
        let prompt = required_str(input, "prompt")?.to_owned();
        let orchestrator = self.orchestrator.clone();
        let auth = caller.auth.clone();
        let task = self
            .tasks
            .spawn(&caller.auth, move |task| {
                Box::pin(async move {
                    let request_id = Uuid::new_v4();
                    let turn = orchestrator.submit_turn_with_request_id(
                        &auth,
                        request_id,
                        &prompt,
                        Uuid::new_v4(),
                        Interface::Mcp,
                        None,
                    );
                    tokio::select! {
                        turn = turn => turn.map(|turn| text_result(turn.answer)).map_err(|e| {
                            warn!(error = %e, "run_prompt task failed");
                            TaskExit::Error(ErrorData::internal_error(e.to_string(), None))
                        }),
                        () = task.cancelled() => {
                            orchestrator.cancel_turn(request_id).await;
                            Err(TaskExit::Cancelled)
                        }
                    }
                })
            })
            .await;
        Ok(task)
    }

    async fn install_skill(&self, input: &Value) -> Result<CallToolResult, ErrorData> {
        let source = required_str(input, "source")?;
        let Some(registry) = self.install_registry.clone() else {
            return Err(ErrorData::internal_error(
                "Skill installation requires a SkillRegistry — none configured",
                None,
            ));
        };
        let name = install_skill_from_source(source, &self.user_skills_dir, registry)
            .await
            .map_err(|e| {
                warn!(source, error = %e, "install_skill failed");
                ErrorData::internal_error(e.to_string(), None)
            })?;
        self.listeners.notify_all_changed().await;
        Ok(text_result(format!("Skill '{name}' installed.")))
    }
}

fn tool(
    name: impl Into<Cow<'static, str>>,
    description: impl Into<Cow<'static, str>>,
    schema: Value,
) -> Tool {
    let schema = match schema {
        Value::Object(map) => map,
        _ => serde_json::Map::from_iter([("type".to_owned(), json!("object"))]),
    };
    Tool::new(name, description, schema)
}

/// Sends `progress` out of a total of 1 when the request asked for progress.
async fn report_progress(context: &RequestContext<RoleServer>, progress: f64, message: &str) {
    let Some(token) = context.meta.get_progress_token() else {
        return;
    };
    let notification = ProgressNotificationParam::new(token, progress)
        .with_total(1.0)
        .with_message(message);
    if let Err(error) = context.peer.notify_progress(notification).await {
        debug!(%error, "progress notification not delivered");
    }
}

fn text_result(text: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(text)])
}

fn required_str<'a>(input: &'a Value, name: &str) -> Result<&'a str, ErrorData> {
    input[name].as_str().ok_or_else(|| {
        ErrorData::invalid_params(format!("Missing required parameter '{name}'"), None)
    })
}

/// What the server advertises in `initialize` and `server/discover`.
pub(crate) fn server_info() -> ServerConfig {
    ServerConfig::new(
        ServerCapabilities::builder()
            .enable_completions()
            .enable_prompts()
            .enable_prompts_list_changed()
            .enable_resources()
            .enable_resources_list_changed()
            .enable_tools()
            .enable_tool_list_changed()
            .enable_tasks()
            .build(),
    )
    .with_server_info(Implementation::new(
        "assistant-mcp-server",
        env!("CARGO_PKG_VERSION"),
    ))
}

/// The notifications a `subscriptions/listen` stream may carry. rmcp narrows
/// this to what the client requested.
pub(crate) fn listenable() -> SubscriptionFilter {
    SubscriptionFilter::builder()
        .tools_list_changed()
        .prompts_list_changed()
        .resources_list_changed()
        .build()
}

impl ServerHandler for AssistantMcpServer {
    fn get_info(&self) -> ServerConfig {
        server_info()
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(SUPPORTED_VERSIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tool_list()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let caller = resolve_caller(&context.extensions)?;
        let tool_name = request.name.as_ref();
        if !caller.may_run_tools() {
            let refusal = format!("the {:?} role cannot run tools", caller.role);
            warn!(tool = %tool_name, %refusal, "MCP tool call refused");
            return Ok(CallToolResult::error(vec![ContentBlock::text(refusal)]).into());
        }
        let arguments = request.arguments.unwrap_or_default();
        let input = Value::Object(arguments.clone());

        // `run-prompt` is exempt from the policy: its tool calls pass the
        // orchestrator's own gate.
        if tool_name == RUN_PROMPT {
            if context
                .client_capabilities()
                .is_some_and(|capabilities| capabilities.supports_tasks())
            {
                return self.spawn_prompt_task(caller, &input).await.map(Into::into);
            }
            return self
                .run_prompt(&caller, &input, &context)
                .await
                .map(Into::into);
        }

        // MCP callers cannot be prompted, so the policy decides alone.
        let ctx = ExecutionContext {
            conversation_id: Uuid::new_v4(),
            agent_id: "default".to_string(),
            turn: 0,
            interface: Interface::Mcp,
            interactive: false,
            run_id: None,
            allowed_tools: None,
            depth: 0,
            user_id: None,
            org_id: None,
            space_id: Some(caller.space_id.clone()),
        }
        .with_auth(&caller.auth);
        let requires_confirmation = self.requires_confirmation(tool_name);
        let resolution = self
            .policy
            .evaluate(&PermissionRequest {
                tool_name,
                params: &input,
                ctx: &ctx,
                requires_confirmation,
                mcp: None,
                task_context: None,
            })
            .await;
        if let Some(refusal) = resolution.refusal(tool_name) {
            warn!(tool = %tool_name, %refusal, "MCP tool call refused");
            return Ok(CallToolResult::error(vec![ContentBlock::text(refusal)]).into());
        }

        if tool_name == INSTALL_SKILL {
            return self.install_skill(&input).await.map(Into::into);
        }

        let params: HashMap<String, Value> = arguments.into_iter().collect();
        let output = self
            .executor
            .execute(tool_name, params, &ctx)
            .await
            .map_err(|e| {
                warn!(tool = %tool_name, error = %e, "Tool execution failed");
                ErrorData::internal_error(e.to_string(), None)
            })?;
        Ok(text_result(output.content).into())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(resources::list(self.catalog.as_ref()).await)
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        Ok(resources::templates())
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        resources::read(self.catalog.as_ref(), &request.uri)
            .await
            .map(Into::into)
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(prompts::list(self.catalog.as_ref()).await)
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        prompts::get(self.catalog.as_ref(), &request)
            .await
            .map(Into::into)
    }

    async fn complete(
        &self,
        request: CompleteRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CompleteResult, ErrorData> {
        prompts::complete(self.catalog.as_ref(), &request).await
    }

    async fn get_task(
        &self,
        request: GetTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<GetTaskResult, ErrorData> {
        let caller = resolve_caller(&context.extensions)?;
        let task = self.tasks.get(&caller.auth, &request.task_id).await?;
        Ok(GetTaskResult::new(task))
    }

    async fn cancel_task(
        &self,
        request: CancelTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<(), ErrorData> {
        let caller = resolve_caller(&context.extensions)?;
        self.tasks.cancel(&caller.auth, &request.task_id).await
    }

    fn accepted_subscription_filter(
        &self,
        _requested: &SubscriptionFilter,
    ) -> Option<SubscriptionFilter> {
        Some(listenable())
    }

    async fn listen(&self, subscription: SubscriptionContext) -> Result<(), ErrorData> {
        self.listeners.listen(subscription).await;
        Ok(())
    }

    async fn on_initialized(&self, context: NotificationContext<RoleServer>) {
        self.listeners.add_legacy_peer(context.peer).await;
    }
}
