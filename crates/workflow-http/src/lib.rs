//! HTTP action executor for workflow nodes.

use std::time::Duration;

use anyhow::{Context, Result};
use assistant_workflow::{WorkflowActionExecutor, WorkflowActionInput, WorkflowActionResult};
use async_trait::async_trait;
use reqwest::{Client, Method, Response, redirect};
use serde_json::Value;
use tokio::time::sleep;
use url::Url;

/// Redirects followed before a request fails, as in reqwest's default policy.
const MAX_REDIRECTS: usize = 10;

/// Which hosts workflow requests may reach. Names match exactly, without
/// regard to case or a trailing dot.
#[derive(Debug, Clone, Default)]
pub struct HostPolicy {
    allowed: Vec<String>,
    blocked: Vec<String>,
}

impl HostPolicy {
    /// An empty `allowed` list allows every host. `blocked` wins over `allowed`.
    pub fn new(allowed: &[String], blocked: &[String]) -> Self {
        let normalize = |hosts: &[String]| hosts.iter().map(|host| normalize(host)).collect();
        Self {
            allowed: normalize(allowed),
            blocked: normalize(blocked),
        }
    }

    fn check(&self, url: &Url) -> Result<()> {
        let host = normalize(url.host_str().context("http_request url missing host")?);
        if self.blocked.contains(&host) {
            anyhow::bail!("host '{host}' is blocked by workflow policy");
        }
        if !self.allowed.is_empty() && !self.allowed.contains(&host) {
            anyhow::bail!("host '{host}' is not in allowed workflow host list");
        }
        Ok(())
    }
}

fn normalize(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// Executes workflow `http_request` action nodes.
pub struct HttpRequestActionExecutor {
    client: Client,
    default_timeout: Duration,
    default_retry_attempts: u32,
    default_retry_backoff: Duration,
    host_policy: HostPolicy,
}

impl HttpRequestActionExecutor {
    /// Creates an executor that only reaches the hosts `policy` allows, also
    /// when a response redirects.
    pub fn with_host_policy(policy: HostPolicy, default_timeout: Duration) -> Result<Self> {
        let redirects = policy.clone();
        let client = Client::builder()
            .redirect(redirect::Policy::custom(move |attempt| {
                if let Err(denied) = redirects.check(attempt.url()) {
                    attempt.error(denied)
                } else if attempt.previous().len() > MAX_REDIRECTS {
                    attempt.error("too many redirects")
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .context("building the workflow HTTP client")?;
        Ok(Self {
            host_policy: policy,
            ..Self::with_client(client, default_timeout)
        })
    }

    /// Creates a new HTTP action executor with a caller-supplied
    /// `reqwest::Client`. Tests pass a client built against a
    /// `wiremock::MockServer` so they can assert request shape and
    /// inject mock responses.
    pub fn with_client(client: Client, default_timeout: Duration) -> Self {
        Self {
            client,
            default_timeout,
            default_retry_attempts: 1,
            default_retry_backoff: Duration::from_millis(250),
            host_policy: HostPolicy::default(),
        }
    }

    async fn map_response(
        &self,
        response_config: Option<&Value>,
        url: &str,
        response: Response,
    ) -> Result<WorkflowActionResult> {
        let status = response.status();
        let headers_obj: serde_json::Map<String, Value> = response
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_string(),
                    Value::String(v.to_str().unwrap_or_default().to_string()),
                )
            })
            .collect();

        let body = response.text().await.unwrap_or_default();
        let body_snippet: String = body.chars().take(400).collect();
        let body_json = serde_json::from_str::<Value>(&body).ok();

        let mut output = serde_json::json!({
            "status": status.as_u16(),
            "ok": status.is_success(),
            "url": url,
            "headers": headers_obj,
            "body_text": body_snippet,
        });

        if let Some(parsed_json) = &body_json {
            output["body_json"] = parsed_json.clone();
            if let Some(pointer) = response_config
                .and_then(|cfg| cfg.get("json_pointer"))
                .and_then(Value::as_str)
            {
                output["mapped"] = parsed_json.pointer(pointer).cloned().unwrap_or(Value::Null);
            }
        }

        let note = format!("http_request {} {url}", status.as_u16());
        if status.is_success() {
            Ok(WorkflowActionResult::success(note).with_output(output))
        } else {
            Ok(WorkflowActionResult::failure(note).with_output(output))
        }
    }
}

#[async_trait]
impl WorkflowActionExecutor for HttpRequestActionExecutor {
    fn action_type(&self) -> &'static str {
        "http_request"
    }

    async fn execute(&self, input: WorkflowActionInput) -> Result<WorkflowActionResult> {
        let url = input
            .config
            .get("url")
            .and_then(Value::as_str)
            .context("http_request missing 'url' string")?;
        let parsed_url = Url::parse(url).context("http_request invalid url")?;
        self.host_policy.check(&parsed_url)?;

        let method = input
            .config
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("POST")
            .parse::<Method>()
            .with_context(|| "invalid HTTP method")?;

        let timeout = input
            .config
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .map(Duration::from_millis)
            .unwrap_or(self.default_timeout);

        let retry_attempts = input
            .config
            .get("retry")
            .and_then(|retry| retry.get("max_attempts"))
            .and_then(Value::as_u64)
            .and_then(|attempts| u32::try_from(attempts).ok())
            .unwrap_or(self.default_retry_attempts)
            .max(1);
        let retry_backoff = input
            .config
            .get("retry")
            .and_then(|retry| retry.get("backoff_ms"))
            .and_then(Value::as_u64)
            .map(Duration::from_millis)
            .unwrap_or(self.default_retry_backoff);

        let body = input.config.get("body").cloned();
        let body_from_trigger = input
            .config
            .get("body_from_trigger")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let headers = input
            .config
            .get("headers")
            .and_then(Value::as_object)
            .cloned();

        let mut last_error: Option<String> = None;
        for attempt in 1..=retry_attempts {
            let mut request = self.client.request(method.clone(), url).timeout(timeout);

            if let Some(headers) = &headers {
                for (name, value) in headers {
                    if let Some(value_str) = value.as_str() {
                        request = request.header(name, value_str);
                    }
                }
            }

            if let Some(body) = &body {
                request = request.json(body);
            } else if body_from_trigger {
                request = request.json(&input.trigger_payload);
            }

            match request.send().await {
                Ok(response) => {
                    return self
                        .map_response(input.config.get("response"), url, response)
                        .await;
                }
                Err(err) => {
                    last_error = Some(format!("{:#}", anyhow::Error::from(err)));
                    if attempt < retry_attempts {
                        sleep(retry_backoff).await;
                    }
                }
            }
        }

        Ok(WorkflowActionResult::failure(format!(
            "http_request failed after {} attempt(s): {}",
            retry_attempts,
            last_error.unwrap_or_else(|| "unknown error".to_string())
        )))
    }
}
