//! Builtin handler for web-fetch tool — fetches a URL and returns stripped text.

use std::collections::HashMap;

use anyhow::Result;
use assistant_core::tool_render::{LinkPreviewData, ToolRenderData};
use assistant_core::{ToolHandler, ToolOutput, types::conversation::ExecutionContext};
use async_trait::async_trait;
use futures::future::join_all;
use scraper::Html;

const DEFAULT_MAX_CHARS: usize = 8000;
const MAX_URLS: usize = 5;

/// Render budget for the `link_preview` view (design D4).
const MAX_RENDER_TITLE_CHARS: usize = 200;
const MAX_RENDER_EXCERPT_CHARS: usize = 280;

pub struct WebFetchHandler {
    client: reqwest::Client,
}

impl WebFetchHandler {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (compatible; AssistantBot/1.0)")
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        Self { client }
    }
}

impl Default for WebFetchHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ToolHandler for WebFetchHandler {
    fn name(&self) -> &str {
        "web-fetch"
    }

    fn callable_from_code(&self) -> bool {
        true
    }

    fn description(&self) -> &str {
        "Fetch web pages and return their text (HTML stripped). Fetch several pages in one call \
         when you need more than one; they load in parallel and a page that fails does not stop \
         the others."
    }

    fn params_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "urls": {
                    "type": "array",
                    "items": {"type": "string"},
                    "minItems": 1,
                    "maxItems": MAX_URLS,
                    "description": "HTTP or HTTPS URLs to fetch"
                },
                "max_chars": {"type": "integer", "minimum": 1, "description": "Max characters to return per page (default: 8000)"}
            },
            "required": ["urls"]
        })
    }

    fn output_schema(&self) -> Option<serde_json::Value> {
        ToolRenderData::schema("link_preview")
    }

    async fn run(
        &self,
        params: HashMap<String, serde_json::Value>,
        _ctx: &ExecutionContext,
    ) -> Result<ToolOutput> {
        let urls = match parse_urls(&params) {
            Ok(urls) => urls,
            Err(message) => return Ok(ToolOutput::error(message)),
        };
        let max_chars = params
            .get("max_chars")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(DEFAULT_MAX_CHARS);

        if let [url] = urls.as_slice() {
            return Ok(self.fetch(url, max_chars).await);
        }
        let pages = join_all(urls.iter().map(|url| self.fetch(url, max_chars))).await;
        let content = urls
            .iter()
            .zip(&pages)
            .map(|(url, page)| format!("===== {url} =====\n{}", page.content))
            .collect::<Vec<_>>()
            .join("\n\n");
        Ok(if pages.iter().any(|page| page.success) {
            ToolOutput::success(content)
        } else {
            ToolOutput::error(content)
        })
    }
}

fn parse_urls(params: &HashMap<String, serde_json::Value>) -> Result<Vec<String>, String> {
    let urls = params
        .get("urls")
        .ok_or("Missing required parameter 'urls'")?;
    let urls: Vec<String> =
        serde_json::from_value(urls.clone()).map_err(|e| format!("Invalid 'urls': {e}"))?;
    match urls.len() {
        0 => Err("'urls' must contain at least one URL".to_string()),
        n if n > MAX_URLS => Err(format!("{n} URLs given; at most {MAX_URLS} per call")),
        _ => Ok(urls),
    }
}

impl WebFetchHandler {
    /// Fetch one page; a failure is an error output.
    async fn fetch(&self, url: &str, max_chars: usize) -> ToolOutput {
        // Validate URL scheme
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return ToolOutput::error(format!(
                "Invalid URL '{}': must start with http:// or https://",
                url
            ));
        }

        // Fetch the page
        let response = match self.client.get(url).send().await {
            Ok(r) => r,
            Err(e) => {
                return ToolOutput::error(format!("Failed to fetch '{}': {}", url, e));
            }
        };

        let final_url = response.url().to_string();
        let status = response.status();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let preview = LinkPreviewData {
            url: url.to_string(),
            final_url: final_url.clone(),
            status: status.as_u16(),
            title: None,
            content_type,
            excerpt: None,
        };
        if !status.is_success() {
            return ToolOutput::error(format!("HTTP {} fetching '{}'", status, url))
                .with_render(ToolRenderData::LinkPreview(preview));
        }

        let html_body = match response.text().await {
            Ok(t) => t,
            Err(e) => {
                return ToolOutput::error(format!(
                    "Failed to read response body from '{}': {}",
                    url, e
                ));
            }
        };

        // Parse and strip HTML
        let document = Html::parse_document(&html_body);

        // Extract title
        let title = extract_title(&document);

        // Extract visible text content
        let text = extract_text(&document);

        let preview = LinkPreviewData {
            title: title
                .as_deref()
                .map(|t| t.chars().take(MAX_RENDER_TITLE_CHARS).collect()),
            excerpt: Some(
                text.chars()
                    .take(MAX_RENDER_EXCERPT_CHARS)
                    .collect::<String>(),
            )
            .filter(|e| !e.is_empty()),
            ..preview
        };

        // Truncate to max_chars
        let truncated = if text.len() > max_chars {
            format!(
                "{}\n\n[Content truncated at {} characters]",
                cut_at_word(&text, max_chars),
                max_chars
            )
        } else {
            text
        };

        let output = if let Some(t) = title {
            format!("Title: {}\nURL: {}\n\n{}", t, final_url, truncated)
        } else {
            format!("URL: {}\n\n{}", final_url, truncated)
        };

        ToolOutput::success(output).with_render(ToolRenderData::LinkPreview(preview))
    }
}

/// The first `max` bytes of `text`, cut after a space when one is near the end.
/// Text without spaces, such as Chinese, is cut between characters.
fn cut_at_word(text: &str, max: usize) -> &str {
    let head = &text[..text.floor_char_boundary(max)];
    match head.trim_end_matches(|c: char| !c.is_whitespace()) {
        words if words.len() >= max / 2 => words,
        _ => head,
    }
}

fn extract_title(document: &Html) -> Option<String> {
    use scraper::Selector;
    let selector = Selector::parse("title").ok()?;
    document
        .select(&selector)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_string())
        .filter(|s| !s.is_empty())
}

fn extract_text(document: &Html) -> String {
    use scraper::Selector;

    // Static, known-valid selectors. If parsing somehow fails we degrade
    // gracefully to a root-only text extraction rather than panicking.
    let root_text_fallback = || {
        document
            .root_element()
            .text()
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let Ok(body_selector) = Selector::parse("body") else {
        return root_text_fallback();
    };
    let Ok(skip_selector) = Selector::parse("script, style, noscript, head") else {
        return root_text_fallback();
    };

    let root = if let Some(body) = document.select(&body_selector).next() {
        body
    } else {
        return root_text_fallback();
    };

    let skip_ids: std::collections::HashSet<_> =
        root.select(&skip_selector).map(|el| el.id()).collect();

    let mut text_parts: Vec<&str> = Vec::new();
    for node in root.descendants() {
        if let Some(el) = scraper::ElementRef::wrap(node)
            && skip_ids.contains(&el.id())
        {
            continue;
        }
        if let Some(text) = node.value().as_text() {
            let t = text.trim();
            if !t.is_empty() {
                text_parts.push(t);
            }
        }
    }

    text_parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_cut_after_a_space_or_between_characters() {
        for (text, expected) in [
            ("one two three", "one two "),
            ("ab caf\u{e9}\u{e9}\u{e9}", "ab caf\u{e9}"),
            (
                "\u{4f60}\u{597d}\u{4e16}\u{754c}",
                "\u{4f60}\u{597d}\u{4e16}",
            ),
            ("a \u{4f60}\u{597d}\u{4e16}\u{754c}", "a \u{4f60}\u{597d}"),
        ] {
            assert_eq!(cut_at_word(text, 9), expected);
        }
    }
}
