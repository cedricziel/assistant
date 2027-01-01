//! Input and output shape of tools that take `{"operations": [...]}`.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde_json::Value;

use assistant_core::ToolOutput;

/// Most operations one call may hold, for `maxItems` in the schema.
pub(crate) const MAX_OPERATIONS: usize = 20;

/// The operations of a call. The error is for the model.
pub(crate) fn parse<T: DeserializeOwned>(
    mut params: HashMap<String, Value>,
) -> Result<Vec<T>, String> {
    match params.remove("operations") {
        Some(Value::Array(operations)) if !operations.is_empty() => operations
            .into_iter()
            .enumerate()
            .map(|(i, op)| {
                // Serde would also read an array, which permission rules do not.
                if !op.is_object() {
                    return Err(format!("operations[{i}] must be an object"));
                }
                serde_json::from_value(op).map_err(|e| format!("operations[{i}]: {e}"))
            })
            .collect(),
        _ => Err("'operations' must be an array of at least one operation".to_string()),
    }
}

/// Collects the result of each operation into one tool output.
pub(crate) struct Report {
    total: usize,
    sections: Vec<String>,
    success: bool,
}

impl Report {
    pub(crate) fn new(total: usize) -> Self {
        Self {
            total,
            sections: Vec::with_capacity(total),
            success: true,
        }
    }

    /// Add the next operation's result. The error is for the model.
    pub(crate) fn push(&mut self, result: Result<String, String>) {
        self.success &= result.is_ok();
        let index = self.sections.len();
        self.sections.push(match result {
            Ok(text) | Err(text) if self.total == 1 => text,
            Ok(text) => format!("===== operations[{index}] =====\n{text}"),
            Err(text) => format!("===== operations[{index}] failed =====\n{text}"),
        });
    }

    /// Successful only if every operation was.
    pub(crate) fn into_output(self) -> ToolOutput {
        let content = self.sections.join("\n\n");
        if self.success {
            ToolOutput::success(content)
        } else {
            ToolOutput::error(content)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::json;

    use super::*;

    #[derive(Debug, PartialEq, Deserialize)]
    #[serde(tag = "action", rename_all = "snake_case")]
    enum Op {
        Ping { to: String },
    }

    fn parse_json(params: Value) -> Result<Vec<Op>, String> {
        parse(serde_json::from_value(params).unwrap())
    }

    #[test]
    fn reads_every_operation() {
        let ping = |to: &str| Op::Ping { to: to.into() };
        assert_eq!(
            parse_json(json!({"operations": [
                {"action": "ping", "to": "a"},
                {"action": "ping", "to": "b"},
            ]})),
            Ok(vec![ping("a"), ping("b")])
        );
    }

    #[test]
    fn names_the_operation_that_is_malformed() {
        let err = parse_json(json!({"operations": [
            {"action": "ping", "to": "a"},
            {"action": "ping"},
        ]}))
        .unwrap_err();
        assert!(err.starts_with("operations[1]: "), "{err}");
        assert!(err.contains("`to`"), "{err}");
    }

    #[test]
    fn a_report_names_the_operations_that_failed() {
        let mut report = Report::new(2);
        report.push(Ok("fine".into()));
        report.push(Err("broken".into()));
        let out = report.into_output();
        assert!(!out.success);
        assert_eq!(
            out.content,
            "===== operations[0] =====\nfine\n\n===== operations[1] failed =====\nbroken"
        );
    }

    #[test]
    fn a_report_of_one_operation_is_its_result() {
        let mut report = Report::new(1);
        report.push(Ok("fine".into()));
        let out = report.into_output();
        assert!(out.success);
        assert_eq!(out.content, "fine");
    }

    #[test]
    fn rejects_calls_without_operations() {
        for params in [
            json!({}),
            json!({"operations": []}),
            json!({"operations": "ping"}),
            json!({"operations": [["ping", "a"]]}),
        ] {
            assert!(parse_json(params.clone()).is_err(), "{params}");
        }
    }
}
