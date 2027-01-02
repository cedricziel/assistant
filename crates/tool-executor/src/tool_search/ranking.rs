//! BM25 ranking of tools against keyword queries.

use std::collections::{HashMap, HashSet};

use rust_stemmers::{Algorithm, Stemmer};

use super::ToolRecord;

/// How many tools one query returns at most.
pub const MAX_MATCHES: usize = 5;

// The usual BM25 parameters: term frequency saturation and length correction.
const K1: f64 = 1.2;
const B: f64 = 0.75;

/// Longer words are identifiers or encoded data. The stemmer can take quadratic
/// time on them, so they are indexed as written.
const MAX_STEMMED_BYTES: usize = 64;

/// Query words that say nothing about a tool. They are often rare in tool
/// descriptions, where they would otherwise decide what matches. Verbs such as
/// "find" or "show" are left out, because tools are named after them.
const FILLER_WORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from", "how",
    "i", "in", "into", "is", "it", "its", "me", "my", "of", "on", "or", "our", "please", "some",
    "that", "the", "their", "these", "this", "those", "to", "was", "we", "what", "which", "with",
    "you", "your",
];

/// For each tool that contains a term, its position and how often it does.
type Postings = Vec<(usize, usize)>;

/// A searchable index over the tools of one turn.
pub struct ToolIndex {
    /// Sorted, which makes the position the tie-breaker of a ranking.
    tools: Vec<ToolRecord>,
    postings: HashMap<String, Postings>,
    /// Number of terms of each tool.
    lengths: Vec<usize>,
    average_length: f64,
}

/// What one query found.
#[derive(Debug)]
pub struct SearchResult<'a> {
    /// The matching tools, best first, at most [`MAX_MATCHES`].
    pub matches: Vec<&'a ToolRecord>,
    /// Words of the query that occur in no tool, lowercased.
    pub unknown_words: Vec<String>,
}

impl ToolIndex {
    pub fn new(mut tools: Vec<ToolRecord>) -> Self {
        tools.sort();
        let stemmer = Stemmer::create(Algorithm::English);
        let mut postings: HashMap<String, Postings> = HashMap::new();
        let mut lengths = Vec::with_capacity(tools.len());
        for (position, tool) in tools.iter().enumerate() {
            // Every MCP tool has the prefix, so it says nothing about one.
            let name = tool.name.strip_prefix("mcp__").unwrap_or(&tool.name);
            let fields = [name, &tool.server, &tool.description];
            let mut counts: HashMap<String, usize> = HashMap::new();
            let params = tool.params.iter().map(String::as_str);
            for word in fields.into_iter().chain(params).flat_map(words) {
                for form in std::iter::once(&word.whole).chain(&word.parts) {
                    *counts.entry(stem(&stemmer, form)).or_default() += 1;
                }
            }
            lengths.push(counts.values().sum());
            for (term, count) in counts {
                postings.entry(term).or_default().push((position, count));
            }
        }
        let average_length = lengths.iter().sum::<usize>() as f64 / tools.len().max(1) as f64;
        Self {
            tools,
            postings,
            lengths,
            average_length,
        }
    }

    /// Ranks the tools against `query`. A tool matches only if it contains the
    /// rarest word of the query that any tool contains, or one of the rarest
    /// if several are equally rare. Without that, a query for a missing
    /// capability would return whatever shares a common word with it.
    pub fn search(&self, query: &str) -> SearchResult<'_> {
        let (terms, unknown_words) = self.query_terms(query);
        let rarest = terms.iter().map(|postings| postings.len()).min();
        let mut scores: HashMap<usize, f64> = terms
            .iter()
            .filter(|postings| Some(postings.len()) == rarest)
            .flat_map(|postings| postings.iter())
            .map(|&(position, _)| (position, 0.0))
            .collect();
        let total = self.tools.len() as f64;
        for postings in terms {
            let containing = postings.len() as f64;
            let idf = (1.0 + (total - containing + 0.5) / (containing + 0.5)).ln();
            for &(position, count) in postings {
                if let Some(score) = scores.get_mut(&position) {
                    let count = count as f64;
                    let length = self.lengths[position] as f64 / self.average_length;
                    *score += idf * count * (K1 + 1.0) / (count + K1 * (1.0 - B + B * length));
                }
            }
        }

        let mut ranked: Vec<(usize, f64)> = scores.into_iter().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        SearchResult {
            matches: ranked
                .into_iter()
                .take(MAX_MATCHES)
                .map(|(position, _)| &self.tools[position])
                .collect(),
            unknown_words,
        }
    }

    /// The tool called exactly `name`.
    pub fn get(&self, name: &str) -> Option<&ToolRecord> {
        self.tools.iter().find(|tool| tool.name == name)
    }

    /// The postings of each different term of `query`, and the words no tool
    /// contains. Both leave out [`FILLER_WORDS`].
    fn query_terms(&self, query: &str) -> (Vec<&Postings>, Vec<String>) {
        let stemmer = Stemmer::create(Algorithm::English);
        let mut seen = HashSet::new();
        let mut terms = Vec::new();
        let mut unknown = Vec::new();
        for word in words(query) {
            if FILLER_WORDS.contains(&word.whole.as_str()) {
                continue;
            }
            // A compound such as `createIssue` is looked up by its parts only
            // if no tool spells it the same way.
            let forms = if word.parts.is_empty()
                || self.postings.contains_key(&stem(&stemmer, &word.whole))
            {
                vec![word.whole]
            } else {
                word.parts
            };
            for form in forms {
                let term = stem(&stemmer, &form);
                if !seen.insert(term.clone()) {
                    continue;
                }
                match self.postings.get(&term) {
                    Some(postings) => terms.push(postings),
                    None => unknown.push(form),
                }
            }
        }
        (terms, unknown)
    }
}

/// One word of a text, lowercased.
struct Word {
    whole: String,
    /// Its pieces if its case changes inside, as in `createIssue`.
    parts: Vec<String>,
}

/// Splits `text` at everything that is not a letter or digit, which covers the
/// `_` and `-` of tool names.
fn words(text: &str) -> impl Iterator<Item = Word> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|chunk| !chunk.is_empty())
        .map(|chunk| {
            let parts = split_at_case_changes(chunk);
            Word {
                whole: chunk.to_lowercase(),
                parts: if parts.len() > 1 { parts } else { Vec::new() },
            }
        })
}

fn split_at_case_changes(chunk: &str) -> Vec<String> {
    let chars: Vec<char> = chunk.chars().collect();
    let lower = |at: usize| chars.get(at).is_some_and(|c| c.is_lowercase());
    let mut parts = Vec::new();
    let mut start = 0;
    for at in 1..chars.len() {
        let before = chars[at - 1];
        // `createIssue` splits before `I`, `HTTPServer` before `S`. Two
        // lowercase letters are needed after an acronym, so `URLs` stays whole.
        let boundary = chars[at].is_uppercase()
            && (before.is_lowercase()
                || before.is_numeric()
                || (before.is_uppercase() && lower(at + 1) && lower(at + 2)));
        if boundary {
            parts.push(chars[start..at].iter().collect::<String>().to_lowercase());
            start = at;
        }
    }
    parts.push(chars[start..].iter().collect::<String>().to_lowercase());
    parts
}

fn stem(stemmer: &Stemmer, word: &str) -> String {
    if word.len() > MAX_STEMMED_BYTES {
        word.to_owned()
    } else {
        stemmer.stem(word).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREATE_ISSUE: &str = "mcp__org_github__create_issue";

    fn tool(server: &str, name: &str, description: &str, params: &[&str]) -> ToolRecord {
        ToolRecord {
            server: server.into(),
            name: name.into(),
            description: description.into(),
            params: params.iter().map(|&param| param.into()).collect(),
        }
    }

    fn github() -> Vec<ToolRecord> {
        vec![
            tool(
                "GitHub",
                CREATE_ISSUE,
                "Create a new issue.",
                &["title", "body"],
            ),
            tool(
                "GitHub",
                "mcp__org_github__list_issues",
                "List issues of a repository.",
                &["state"],
            ),
            tool(
                "GitHub",
                "mcp__org_github__create_branch",
                "Create a branch.",
                &["ref"],
            ),
        ]
    }

    fn names(result: &SearchResult<'_>) -> Vec<String> {
        result
            .matches
            .iter()
            .map(|tool| tool.name.clone())
            .collect()
    }

    fn found(tools: Vec<ToolRecord>, query: &str) -> Vec<String> {
        names(&ToolIndex::new(tools).search(query))
    }

    #[test]
    fn matches_other_word_forms() {
        let found = found(github(), "created issues");
        assert_eq!(found.first().map(String::as_str), Some(CREATE_ISSUE));
    }

    #[test]
    fn matches_the_server_name() {
        let tools = vec![
            tool("Linear", "mcp__a__search", "Search.", &[]),
            tool("Notion", "mcp__b__search", "Search.", &[]),
        ];
        assert_eq!(found(tools, "linear"), ["mcp__a__search"]);
    }

    #[test]
    fn matches_parameter_names_split_at_case_changes() {
        let tools = vec![
            tool("A", "mcp__a__send", "Send.", &["channelId"]),
            tool("A", "mcp__a__read", "Read.", &["path"]),
        ];
        assert_eq!(found(tools, "channel"), ["mcp__a__send"]);
    }

    #[test]
    fn splits_names_at_case_changes_and_acronyms() {
        let tools = vec![
            tool("A", "mcp__a__getHTTPServer", "", &[]),
            tool("A", "mcp__a__other", "", &[]),
        ];
        let index = ToolIndex::new(tools);
        for query in ["http", "server", "getHTTPServer"] {
            assert_eq!(
                names(&index.search(query)),
                ["mcp__a__getHTTPServer"],
                "query {query}"
            );
        }
    }

    #[test]
    fn a_compound_word_also_matches_as_written() {
        let tools = vec![tool("GitHub", "mcp__a__search", "Search.", &[])];
        let index = ToolIndex::new(tools);
        for query in ["github", "GitHub"] {
            let result = index.search(query);
            assert_eq!(names(&result), ["mcp__a__search"], "query {query}");
            assert!(result.unknown_words.is_empty(), "query {query}");
        }
    }

    #[test]
    fn an_unknown_compound_word_is_searched_by_its_parts() {
        let index = ToolIndex::new(github());
        let result = index.search("createIssue");
        assert_eq!(
            names(&result).first().map(String::as_str),
            Some(CREATE_ISSUE)
        );
        assert!(result.unknown_words.is_empty());
    }

    #[test]
    fn a_missing_capability_finds_nothing() {
        let index = ToolIndex::new(github());
        let result = index.search("gmail");
        assert!(result.matches.is_empty());
        assert_eq!(result.unknown_words, ["gmail"]);
    }

    #[test]
    fn a_match_needs_the_rarest_known_word() {
        // "create" is in two tools, "branch" in one.
        let index = ToolIndex::new(github());
        let result = index.search("create branch");
        assert_eq!(names(&result), ["mcp__org_github__create_branch"]);
    }

    #[test]
    fn filler_words_neither_select_tools_nor_count_as_unknown() {
        // "the" is in one tool, "issue" in two.
        let mut tools = github();
        tools.push(tool(
            "GitHub",
            "mcp__org_github__open_pull_request",
            "Open the pull request.",
            &[],
        ));
        let index = ToolIndex::new(tools);
        let result = index.search("close the issue for me");
        let mut found = names(&result);
        found.sort();
        assert_eq!(found, [CREATE_ISSUE, "mcp__org_github__list_issues"]);
        assert_eq!(result.unknown_words, ["close"]);
        assert!(index.search("the").matches.is_empty());
    }

    #[test]
    fn equally_rare_words_each_match() {
        let found = found(github(), "branch title");
        assert_eq!(found.len(), 2, "{found:?}");
    }

    #[test]
    fn reports_unknown_words_once_next_to_matches() {
        let index = ToolIndex::new(github());
        let result = index.search("Create Gmail draft gmail");
        assert!(!result.matches.is_empty());
        assert_eq!(result.unknown_words, ["gmail", "draft"]);
    }

    #[test]
    fn the_mcp_prefix_is_not_searchable() {
        assert!(found(github(), "mcp").is_empty());
    }

    #[test]
    fn returns_at_most_five_ordering_ties_by_server_then_name() {
        let mut tools: Vec<ToolRecord> = (0..8)
            .map(|n| tool("B", &format!("mcp__b__ping_{n}"), "Ping.", &[]))
            .collect();
        tools.push(tool("A", "mcp__z__ping_9", "Ping.", &[]));
        let expected = [
            "mcp__z__ping_9",
            "mcp__b__ping_0",
            "mcp__b__ping_1",
            "mcp__b__ping_2",
            "mcp__b__ping_3",
        ];
        assert_eq!(found(tools.clone(), "ping"), expected);
        tools.reverse();
        assert_eq!(found(tools, "ping"), expected);
    }

    #[test]
    fn ranks_the_more_specific_tool_first() {
        let tools = vec![
            tool(
                "A",
                "mcp__a__aaa",
                "Manage files, users, teams and one issue of the whole workspace.",
                &[],
            ),
            tool("A", "mcp__a__zzz", "Issue.", &[]),
        ];
        assert_eq!(found(tools, "issue"), ["mcp__a__zzz", "mcp__a__aaa"]);
    }

    #[test]
    fn looks_up_exact_names() {
        let index = ToolIndex::new(github());
        assert_eq!(
            index
                .get(CREATE_ISSUE)
                .map(|tool| tool.description.as_str()),
            Some("Create a new issue.")
        );
        assert!(index.get("create_issue").is_none());
    }

    #[test]
    fn copes_with_odd_input() {
        let empty = ToolIndex::new(Vec::new());
        assert!(empty.search("anything").matches.is_empty());
        assert!(empty.get("anything").is_none());

        let long = "ay".repeat(200_000);
        let tools = vec![tool(
            "Wetter",
            "mcp__a__météo",
            "Überprüft 天气 ー İ.",
            &[&long],
        )];
        let index = ToolIndex::new(tools);
        for query in ["", "   ", "_-_", &long] {
            assert!(index.search(query).matches.len() <= 1);
        }
        assert_eq!(names(&index.search("天气")), ["mcp__a__météo"]);
        assert_eq!(names(&index.search("ÜBERPRÜFT")), ["mcp__a__météo"]);
    }

    #[test]
    fn searches_thousands_of_tools() {
        let tools: Vec<ToolRecord> = (0..5_000)
            .map(|n| tool("Big", &format!("mcp__big__tool_{n}"), "Does a thing.", &[]))
            .collect();
        let index = ToolIndex::new(tools);
        let query = "thing ".repeat(10_000) + "4321";
        assert_eq!(names(&index.search(&query)), ["mcp__big__tool_4321"]);
    }
}
