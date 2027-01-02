//! The arguments a `tools.<name>` command line stands for.
//!
//! The command line is the script's. It becomes the JSON text of an arguments
//! object, which is bounded and parsed like the arguments Python sends.

use std::collections::HashSet;

use assistant_core::text::preview;
use serde::de::IgnoredAny;
use serde_json::{Map, Value};

/// The characters of a flag or argument quoted back in an error.
const MAX_QUOTED_CHARS: usize = 40;

/// The arguments object `args` stand for, as JSON text: `--name value` flags,
/// or the whole object after `--json`. `properties` are the tool's parameters.
pub(crate) fn arguments(
    args: &[String],
    properties: Option<&Map<String, Value>>,
) -> Result<String, String> {
    if let [flag, object] = args
        && flag == "--json"
    {
        return Ok(object.clone());
    }
    let mut pairs = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.next() {
        let Some(flag) = arg.strip_prefix("--").filter(|flag| !flag.is_empty()) else {
            return Err(format!(
                "unexpected '{}': pass parameters as --name value, or all of them as --json",
                preview(arg, MAX_QUOTED_CHARS)
            ));
        };
        let (name, inline) = match flag.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (flag, None),
        };
        if name == "json" {
            return Err(
                "--json takes the whole arguments object, and no other flags with it".to_owned(),
            );
        }
        let shown = preview(name, MAX_QUOTED_CHARS);
        if !seen.insert(name) {
            return Err(format!("--{shown} is given twice"));
        }
        let types = declared_types(properties, name);
        let value = match inline {
            Some(value) => value,
            // A switch: `--name` alone means true.
            None if types == ["boolean"] => rest
                .next_if(|next| matches!(next.as_str(), "true" | "false"))
                .map_or("true", String::as_str),
            None => rest
                .next()
                .ok_or_else(|| format!("--{shown} needs a value"))?,
        };
        let value = if types.contains(&"string") {
            quoted(value)
        } else if serde_json::from_str::<IgnoredAny>(value).is_ok() {
            value.to_owned()
        } else if types.is_empty() {
            quoted(value)
        } else {
            return Err(format!(
                "--{shown} takes a value of type {}, written as JSON",
                types.join(" or ")
            ));
        };
        pairs.push(format!("{}:{value}", quoted(name)));
    }
    Ok(format!("{{{}}}", pairs.join(",")))
}

/// The JSON types the schema allows for `name`; none when it does not say.
fn declared_types<'a>(properties: Option<&'a Map<String, Value>>, name: &str) -> Vec<&'a str> {
    match properties
        .and_then(|properties| properties.get(name))
        .and_then(|property| property.get("type"))
    {
        Some(Value::String(one)) => vec![one],
        Some(Value::Array(several)) => several.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}
