//! `[sandbox.network]` configuration section: the hosts an organization opens
//! to sandboxed code. Without a listed host the code has no network at all.
//!
//! The section is read by hand instead of derived, so that every error names
//! the entry and none repeats a configured value that could be a secret.

use std::collections::HashSet;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::secret::Secret;

const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// `[sandbox]` in `org.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OrgSandboxConfig {
    pub network: SandboxNetworkConfig,
}

/// `[sandbox.network]` in `org.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SandboxNetworkConfig {
    pub hosts: Vec<NetworkHost>,
}

/// One `[[sandbox.network.hosts]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkHost {
    /// A lower-case host name, IP address or `*.` subdomain pattern.
    pub host: String,
    /// The host may resolve to a non-public address.
    pub private: bool,
    /// Ports open to HTTPS: 443 unless the entry names any port.
    pub https_ports: Vec<u16>,
    /// Ports open to plain HTTP: none unless the entry names them.
    pub http_ports: Vec<u16>,
    /// Allowed methods; `None` allows every method.
    pub methods: Option<Vec<String>>,
    /// Allowed path prefixes; `None` allows every path.
    pub paths: Option<Vec<String>>,
    pub secrets: Vec<NetworkSecret>,
}

/// One `[[sandbox.network.hosts.secrets]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkSecret {
    /// The environment variable the code reads the placeholder from.
    pub name: String,
    /// The request header the value is sent in.
    pub header: String,
    /// From `value`, or from the environment variable `value_env` names.
    /// Never serialized, so a value from the environment is not written out.
    #[serde(skip_serializing)]
    pub value: Secret,
}

impl<'de> Deserialize<'de> for SandboxNetworkConfig {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        Self::parse(&value, |name| std::env::var(name).ok()).map_err(serde::de::Error::custom)
    }
}

impl SandboxNetworkConfig {
    /// Validate the section, reading `value_env` variables through `env`.
    fn parse(value: &Value, env: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let entry = "sandbox.network";
        let table = table(value, entry)?;
        known_keys(table, &["hosts"], entry)?;

        let mut names = HashSet::new();
        let hosts = entries(table, "hosts", entry)?
            .iter()
            .enumerate()
            .map(|(i, value)| parse_host(value, &format!("{entry}.hosts[{i}]"), &env, &mut names))
            .collect::<Result<_, _>>()?;
        Ok(Self { hosts })
    }
}

fn parse_host(
    value: &Value,
    position: &str,
    env: &impl Fn(&str) -> Option<String>,
    names: &mut HashSet<String>,
) -> Result<NetworkHost, String> {
    let table = table(value, position)?;
    let host = required_string(table, "host", position)?;
    // A URL with a password in it must not reach the log.
    let entry = if host.contains('@') {
        position.to_string()
    } else {
        format!("{position} ({host})")
    };
    let host = host.to_ascii_lowercase();
    if !host.is_empty() && host.chars().all(|c| c == '*' || c == '.') {
        return Err(format!("{entry}: the pattern matches every host"));
    }
    if !is_host_pattern(&host) {
        return Err(format!(
            "{entry}: not a host name, IP address or `*.domain.tld` pattern \
             (no scheme, port or path)"
        ));
    }
    known_keys(
        table,
        &[
            "host",
            "private",
            "https_ports",
            "http_ports",
            "methods",
            "paths",
            "secrets",
        ],
        &entry,
    )?;

    let private = match table.get("private") {
        None => false,
        Some(Value::Boolean(private)) => *private,
        Some(_) => return Err(format!("{entry}: `private` must be true or false")),
    };
    if private && host.starts_with("*.") {
        return Err(format!(
            "{entry}: `private` opens one name or address, not a `*.` pattern"
        ));
    }
    let (https_ports, http_ports) = ports(table, &entry)?;
    let methods = string_list(table, "methods", &entry)?;
    if methods
        .iter()
        .flatten()
        .any(|method| !METHODS.contains(&method.as_str()))
    {
        return Err(format!(
            "{entry}: `methods` takes only {}",
            METHODS.join(", ")
        ));
    }
    let paths = string_list(table, "paths", &entry)?;
    if !paths.iter().flatten().all(|path| is_path_prefix(path)) {
        return Err(format!(
            "{entry}: `paths` takes prefixes that start with `/`, without `*`, `?`, `#`, \
             `%`, spaces, empty segments, `.` or `..`"
        ));
    }
    let secrets = entries(table, "secrets", &entry)?
        .iter()
        .enumerate()
        .map(|(i, value)| parse_secret(value, &format!("{entry}.secrets[{i}]"), env, names))
        .collect::<Result<Vec<_>, _>>()?;
    if !secrets.is_empty() && https_ports.is_empty() {
        return Err(format!(
            "{entry}: a secret is only sent over HTTPS, and the entry opens no HTTPS port"
        ));
    }

    Ok(NetworkHost {
        host,
        private,
        https_ports,
        http_ports,
        methods,
        paths,
        secrets,
    })
}

fn parse_secret(
    value: &Value,
    position: &str,
    env: &impl Fn(&str) -> Option<String>,
    names: &mut HashSet<String>,
) -> Result<NetworkSecret, String> {
    let table = table(value, position)?;
    let name = required_string(table, "name", position)?;
    if !is_variable_name(name) {
        return Err(format!(
            "{position}: `name` must be an environment variable name"
        ));
    }
    let entry = format!("{position} ({name})");
    known_keys(table, &["name", "header", "value", "value_env"], &entry)?;
    if !names.insert(name.to_string()) {
        return Err(format!(
            "{entry}: the name is already used by another secret"
        ));
    }

    let header = required_string(table, "header", &entry)?;
    if !is_header_name(header) {
        return Err(format!("{entry}: `header` must be an HTTP header name"));
    }
    // The host check reads it.
    if header.eq_ignore_ascii_case("host") {
        return Err(format!("{entry}: `header` cannot be `Host`"));
    }

    let value = match (table.get("value"), table.get("value_env")) {
        (Some(Value::String(value)), None) => Secret::new(value.as_str()),
        (Some(_), None) => return Err(format!("{entry}: `value` must be a string")),
        (None, Some(Value::String(variable))) => {
            // Anything else is likely the value itself, so it is not echoed.
            if !is_variable_name(variable) {
                return Err(format!(
                    "{entry}: `value_env` must be an environment variable name, not a value"
                ));
            }
            match env(variable) {
                Some(value) if !value.trim().is_empty() => Secret::new(value),
                _ => {
                    return Err(format!(
                        "{entry}: no value, the environment variable {variable} is unset or empty"
                    ));
                }
            }
        }
        (None, Some(_)) => return Err(format!("{entry}: `value_env` must be a string")),
        (Some(_), Some(_)) => {
            return Err(format!("{entry}: set `value` or `value_env`, not both"));
        }
        (None, None) => return Err(format!("{entry}: no value, set `value` or `value_env`")),
    };
    if value.is_blank() {
        return Err(format!("{entry}: `value` is empty"));
    }
    // A line break would add headers or a request of its own.
    if value.expose().chars().any(|c| c.is_control() && c != '\t') {
        return Err(format!(
            "{entry}: `value` holds a line break or another control character"
        ));
    }

    Ok(NetworkSecret {
        name: name.to_string(),
        header: header.to_string(),
        value,
    })
}

fn table<'a>(value: &'a Value, entry: &str) -> Result<&'a Table, String> {
    value
        .as_table()
        .ok_or_else(|| format!("{entry}: must be a table"))
}

fn known_keys(table: &Table, known: &[&str], entry: &str) -> Result<(), String> {
    match table.keys().find(|key| !known.contains(&key.as_str())) {
        Some(key) => Err(format!(
            "{entry}: unknown key `{key}`, expected one of {}",
            known.join(", ")
        )),
        None => Ok(()),
    }
}

/// The array under `key`, empty when absent.
fn entries<'a>(table: &'a Table, key: &str, entry: &str) -> Result<&'a [Value], String> {
    match table.get(key) {
        None => Ok(&[]),
        Some(Value::Array(values)) => Ok(values),
        Some(_) => Err(format!("{entry}: `{key}` must be an array of tables")),
    }
}

fn required_string<'a>(table: &'a Table, key: &str, entry: &str) -> Result<&'a str, String> {
    table
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{entry}: `{key}` is required and must be a string"))
}

/// The HTTPS and HTTP ports of an entry.
fn ports(table: &Table, entry: &str) -> Result<(Vec<u16>, Vec<u16>), String> {
    let https = port_list(table, "https_ports", entry)?;
    let http = port_list(table, "http_ports", entry)?;
    if https.is_none() && http.is_none() {
        return Ok((vec![443], Vec::new()));
    }
    let (https, http) = (https.unwrap_or_default(), http.unwrap_or_default());
    match https.iter().find(|port| http.contains(port)) {
        Some(port) => Err(format!(
            "{entry}: port {port} is named for both HTTPS and HTTP"
        )),
        None => Ok((https, http)),
    }
}

/// The ports under `key`, not empty for the same reason as a string list.
fn port_list(table: &Table, key: &str, entry: &str) -> Result<Option<Vec<u16>>, String> {
    let Some(value) = table.get(key) else {
        return Ok(None);
    };
    value
        .as_array()
        .filter(|values| !values.is_empty())
        .and_then(|values| {
            values
                .iter()
                .map(|value| {
                    value
                        .as_integer()
                        .and_then(|port| u16::try_from(port).ok())
                        .filter(|port| *port != 0)
                })
                .collect::<Option<Vec<_>>>()
        })
        .map(Some)
        .ok_or_else(|| format!("{entry}: `{key}` must be a non-empty array of port numbers"))
}

/// The strings under `key`. An empty list is rejected because it could mean
/// "none" or "all".
fn string_list(table: &Table, key: &str, entry: &str) -> Result<Option<Vec<String>>, String> {
    let Some(value) = table.get(key) else {
        return Ok(None);
    };
    value
        .as_array()
        .filter(|values| !values.is_empty())
        .and_then(|values| {
            values
                .iter()
                .map(|value| value.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
        })
        .map(Some)
        .ok_or_else(|| format!("{entry}: `{key}` must be a non-empty array of strings"))
}

fn is_host_pattern(host: &str) -> bool {
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }
    let (name, min_labels) = match host.strip_prefix("*.") {
        // `*.com` would open a whole top-level domain.
        Some(suffix) => (suffix, 2),
        None => (host, 1),
    };
    let labels: Vec<&str> = name.split('.').collect();
    name.len() <= 253
        && labels.len() >= min_labels
        && labels.iter().all(|label| is_label(label))
        // All digits at the end is a mistyped IPv4 address.
        && labels
            .last()
            .is_some_and(|label| !label.bytes().all(|b| b.is_ascii_digit()))
}

fn is_label(label: &str) -> bool {
    (1..=63).contains(&label.len())
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A normalized absolute path, written without escapes: the engine takes no
/// other prefix.
fn is_path_prefix(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-._~!$&'()+,;=:@".contains(&b);
    let segments: Vec<&str> = rest.split('/').collect();
    path.bytes().all(plain)
        && segments.iter().enumerate().all(|(i, segment)| {
            let name = segment.split(';').next().unwrap_or_default();
            // Only the last segment may be empty, for a trailing `/`.
            (!segment.is_empty() || i + 1 == segments.len()) && name != "." && name != ".."
        })
}

fn is_variable_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// An HTTP token (RFC 9110, section 5.6.2).
fn is_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::SandboxNetworkConfig;
    use crate::secret::Secret;
    use crate::types::agent::OrgConfig;

    const EXAMPLE: &str = r#"
[[sandbox.network.hosts]]
host = "homeassistant.local"
private = true
https_ports = [8123]
methods = ["GET"]
paths = ["/api/states"]

[[sandbox.network.hosts.secrets]]
name = "HA_TOKEN"
header = "Authorization"
value_env = "HOME_ASSISTANT_TOKEN"
"#;

    fn env(name: &str) -> Option<String> {
        match name {
            "HOME_ASSISTANT_TOKEN" => Some("sk-from-env".to_string()),
            "BLANK" => Some("  ".to_string()),
            _ => None,
        }
    }

    fn parse(toml: &str) -> Result<SandboxNetworkConfig, String> {
        let document: toml::Table = toml::from_str(toml).unwrap();
        let network = &document["sandbox"]["network"];
        SandboxNetworkConfig::parse(network, env)
    }

    fn error_for_host(host: &str) -> String {
        parse(&format!("[[sandbox.network.hosts]]\nhost = \"{host}\"")).unwrap_err()
    }

    fn with_secret(secret: &str) -> String {
        format!(
            "[[sandbox.network.hosts]]\nhost = \"a.example\"\n\
             [[sandbox.network.hosts.secrets]]\n{secret}"
        )
    }

    /// The error `load_org_config` reports for `org.toml` content `toml`.
    fn load_error(toml: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = crate::config::org_config_path(dir.path(), "acme").unwrap();
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(""))).unwrap();
        std::fs::write(&path, toml).unwrap();
        let err = crate::config::load_org_config(dir.path(), "acme").unwrap_err();
        format!("{err:#}\n{err:?}")
    }

    #[test]
    fn the_design_example_parses_and_resolves_its_secret() {
        let config = parse(EXAMPLE).unwrap();
        let [host] = config.hosts.as_slice() else {
            panic!("one host: {config:?}");
        };
        assert_eq!(host.host, "homeassistant.local");
        assert!(host.private);
        assert_eq!(host.https_ports, [8123]);
        assert_eq!(host.http_ports, [0u16; 0]);
        assert_eq!(host.methods, Some(vec!["GET".to_string()]));
        assert_eq!(host.paths, Some(vec!["/api/states".to_string()]));
        let [secret] = host.secrets.as_slice() else {
            panic!("one secret: {host:?}");
        };
        assert_eq!(secret.name, "HA_TOKEN");
        assert_eq!(secret.header, "Authorization");
        assert_eq!(secret.value.expose(), "sk-from-env");
        assert!(
            !format!("{config:?}").contains("sk-from-env"),
            "Debug must redact"
        );
    }

    #[test]
    fn a_host_alone_is_public_and_unrestricted() {
        let config: OrgConfig =
            toml::from_str("[[sandbox.network.hosts]]\nhost = \"API.Example.com\"").unwrap();
        let host = &config.sandbox.network.hosts[0];
        assert_eq!(host.host, "api.example.com");
        assert!(!host.private);
        assert_eq!(host.methods, None);
        assert_eq!(host.paths, None);
        assert!(host.secrets.is_empty());
        assert_eq!(host.https_ports, [443], "HTTPS on 443 only");
        assert_eq!(host.http_ports, [0u16; 0]);
    }

    #[test]
    fn an_entry_that_names_ports_opens_exactly_those() {
        for (lines, https, http) in [
            ("https_ports = [8443]", vec![8443], vec![]),
            ("http_ports = [80]", vec![], vec![80]),
            (
                "https_ports = [443, 8443]\nhttp_ports = [65535]",
                vec![443, 8443],
                vec![65535],
            ),
        ] {
            let config = parse(&format!(
                "[[sandbox.network.hosts]]\nhost = \"a.example\"\n{lines}"
            ))
            .unwrap();
            assert_eq!(config.hosts[0].https_ports, https, "{lines}");
            assert_eq!(config.hosts[0].http_ports, http, "{lines}");
        }
    }

    #[test]
    fn bad_ports_are_rejected() {
        for (lines, expected) in [
            ("https_ports = []", "https_ports"),
            ("http_ports = []", "http_ports"),
            ("https_ports = [0]", "https_ports"),
            ("http_ports = [65536]", "http_ports"),
            ("https_ports = [-1]", "https_ports"),
            ("https_ports = [\"443\"]", "https_ports"),
            ("https_ports = 443", "https_ports"),
            ("https_ports = [80]\nhttp_ports = [80]", "both"),
        ] {
            let err = parse(&format!(
                "[[sandbox.network.hosts]]\nhost = \"a.example\"\n{lines}"
            ))
            .unwrap_err();
            assert!(err.contains("hosts[0] (a.example)"), "{lines}: {err}");
            assert!(err.contains(expected), "{lines}: {err}");
        }
    }

    #[test]
    fn private_opens_one_host_not_a_family() {
        let err = parse("[[sandbox.network.hosts]]\nhost = \"*.example.com\"\nprivate = true")
            .unwrap_err();
        assert!(err.contains("hosts[0] (*.example.com)"), "{err}");
        assert!(err.contains("private"), "{err}");
    }

    #[test]
    fn a_secret_needs_an_https_port() {
        let err = parse(
            "[[sandbox.network.hosts]]\nhost = \"a.example\"\nhttp_ports = [80]\n\
             [[sandbox.network.hosts.secrets]]\nname = \"T\"\nheader = \"X-Key\"\nvalue = \"sk-plain\"",
        )
        .unwrap_err();
        assert!(err.contains("hosts[0] (a.example)"), "{err}");
        assert!(err.contains("HTTPS"), "{err}");
        assert!(!err.contains("sk-plain"), "{err}");
    }

    #[test]
    fn a_secret_that_could_change_the_request_is_rejected() {
        for (secret, expected) in [
            (
                "header = \"X-Key\"\nvalue = \"sk-a\\r\\nX-Evil: 1\"",
                "value",
            ),
            ("header = \"X-Key\"\nvalue = \"sk-a\\n\"", "value"),
            ("header = \"X-Key\"\nvalue = \"sk-a\\u0000b\"", "value"),
            ("header = \"Host\"\nvalue = \"sk-a\"", "header"),
            ("header = \"hOST\"\nvalue = \"sk-a\"", "header"),
        ] {
            let err = parse(&with_secret(&format!("name = \"T\"\n{secret}"))).unwrap_err();
            assert!(err.contains("secrets[0] (T)"), "{secret}: {err}");
            assert!(err.contains(expected), "{secret}: {err}");
            assert!(!err.contains("sk-"), "{secret}: {err}");
        }
    }

    #[test]
    fn no_section_means_no_hosts() {
        let config: OrgConfig = toml::from_str("").unwrap();
        assert!(config.sandbox.network.hosts.is_empty());
    }

    #[test]
    fn an_inline_value_is_accepted() {
        let config = parse(&with_secret(
            "name = \"T\"\nheader = \"X-Key\"\nvalue = \"sk-inline\"",
        ))
        .unwrap();
        assert_eq!(config.hosts[0].secrets[0].value, Secret::new("sk-inline"));
    }

    #[test]
    fn wildcard_subdomains_and_ip_addresses_are_hosts() {
        for host in ["*.example.com", "192.168.1.5", "::1", "nas", "my_host.lan"] {
            let config = parse(&format!("[[sandbox.network.hosts]]\nhost = \"{host}\""));
            assert!(config.is_ok(), "{host}: {config:?}");
        }
    }

    #[test]
    fn match_all_patterns_are_rejected() {
        for host in ["*", "*.*", "**"] {
            let err = error_for_host(host);
            assert!(err.contains("matches every host"), "{host}: {err}");
            assert!(err.contains(&format!("hosts[0] ({host})")), "{err}");
        }
    }

    #[test]
    fn malformed_hosts_are_rejected() {
        for host in [
            "",
            "https://a.example",
            "a.example/path",
            "a.example:443",
            "a example",
            "a..example",
            ".example",
            "a.example.",
            "-a.example",
            "a.*.example",
            "api*.example.com",
            "*.com",
            "999.999.999.999",
            "[::1]",
        ] {
            let err = error_for_host(host);
            assert!(err.contains("hosts[0]"), "{host}: {err}");
            assert!(err.contains("not a host"), "{host}: {err}");
        }
    }

    #[test]
    fn credentials_in_a_host_are_not_echoed() {
        let err = error_for_host("user:sk-url@a.example");
        assert!(!err.contains("sk-url"), "{err}");
    }

    #[test]
    fn unknown_keys_are_rejected_at_every_level() {
        for (toml, entry) in [
            ("[sandbox.network]\nallow = []", "sandbox.network"),
            (
                "[[sandbox.network.hosts]]\nhost = \"a.example\"\nmethod = \"GET\"",
                "hosts[0] (a.example)",
            ),
            (
                "[[sandbox.network.hosts]]\nhost = \"a.example\"\n\
                 [[sandbox.network.hosts.secrets]]\nname = \"T\"\nvalu = \"sk-typo\"",
                "secrets[0] (T)",
            ),
        ] {
            let err = parse(toml).unwrap_err();
            assert!(err.contains("unknown key"), "{err}");
            assert!(err.contains(entry), "{entry}: {err}");
            assert!(!err.contains("sk-typo"), "{err}");
        }
        assert!(toml::from_str::<OrgConfig>("[sandbox]\nmax_concurrent_runs = 2").is_err());
    }

    #[test]
    fn bad_methods_paths_and_types_are_rejected() {
        for (line, expected) in [
            ("methods = [\"get\"]", "methods"),
            ("methods = [\"FETCH\"]", "methods"),
            ("methods = []", "methods"),
            ("methods = \"GET\"", "methods"),
            ("paths = []", "paths"),
            ("paths = [\"api\"]", "paths"),
            ("paths = [\"/a?b=1\"]", "paths"),
            ("paths = [\"/a/*\"]", "paths"),
            ("paths = [\"/a/../b\"]", "paths"),
            ("private = \"yes\"", "private"),
            ("secrets = \"sk-flat\"", "secrets"),
            ("secrets = [\"sk-flat\"]", "secrets"),
        ] {
            let err = parse(&format!(
                "[[sandbox.network.hosts]]\nhost = \"a.example\"\n{line}"
            ))
            .unwrap_err();
            assert!(err.contains("hosts[0] (a.example)"), "{line}: {err}");
            assert!(err.contains(expected), "{line}: {err}");
            assert!(!err.contains("sk-flat"), "{line}: {err}");
        }
    }

    #[test]
    fn a_path_prefix_is_a_normalized_path() {
        for path in [
            "//a",
            "/a//b",
            "/a/./b",
            "/a/..;x/b",
            "/a%2Fb",
            "/a%20b",
            "/a\\\\b",
            "/a<b>",
            "/a{b}",
            "/ä",
        ] {
            let err = parse(&format!(
                "[[sandbox.network.hosts]]\nhost = \"a.example\"\npaths = [\"{path}\"]"
            ))
            .unwrap_err();
            assert!(err.contains("paths"), "{path}: {err}");
        }
        for path in ["/", "/a/", "/api/v1.0/x_y-z~", "/a:b@c;d=1,e&f+g!$'()"] {
            let config = parse(&format!(
                "[[sandbox.network.hosts]]\nhost = \"a.example\"\npaths = [\"{path}\"]"
            ));
            assert!(config.is_ok(), "{path}: {config:?}");
        }
    }

    #[test]
    fn a_missing_secret_value_names_the_secret() {
        for secret in [
            "name = \"T\"\nheader = \"X-Key\"",
            "name = \"T\"\nheader = \"X-Key\"\nvalue = \"\"",
            "name = \"T\"\nheader = \"X-Key\"\nvalue_env = \"UNSET\"",
            "name = \"T\"\nheader = \"X-Key\"\nvalue_env = \"BLANK\"",
            "name = \"T\"\nheader = \"X-Key\"\nvalue = 12345",
            "name = \"T\"\nheader = \"X-Key\"\nvalue = \"sk-both\"\nvalue_env = \"UNSET\"",
            "name = \"T\"\nheader = \"X-Key\"\nvalue_env = \"sk-pasted-here\"",
        ] {
            let err = parse(&with_secret(secret)).unwrap_err();
            assert!(err.contains("secrets[0] (T)"), "{secret}: {err}");
            assert!(err.contains("value"), "{secret}: {err}");
            for value in ["12345", "sk-both", "sk-pasted-here"] {
                assert!(!err.contains(value), "{secret}: {err}");
            }
        }
    }

    #[test]
    fn bad_secret_names_and_headers_are_rejected_without_echoing_them() {
        for (secret, expected) in [
            ("header = \"X-Key\"\nvalue = \"v\"", "name"),
            (
                "name = \"sk-name\"\nheader = \"X-Key\"\nvalue = \"v\"",
                "name",
            ),
            ("name = \"T\"\nvalue = \"v\"", "header"),
            (
                "name = \"T\"\nheader = \"Authorization: sk-header\"\nvalue = \"v\"",
                "header",
            ),
        ] {
            let err = parse(&with_secret(secret)).unwrap_err();
            assert!(err.contains("secrets[0]"), "{secret}: {err}");
            assert!(err.contains(expected), "{secret}: {err}");
            assert!(!err.contains("sk-"), "{secret}: {err}");
        }
    }

    #[test]
    fn secret_names_are_unique_across_hosts() {
        let secret = "name = \"T\"\nheader = \"X-Key\"\nvalue = \"sk-dup\"";
        let err = parse(&format!(
            "{first}\n[[sandbox.network.hosts]]\nhost = \"b.example\"\n\
             [[sandbox.network.hosts.secrets]]\n{secret}",
            first = with_secret(secret)
        ))
        .unwrap_err();
        assert!(err.contains("hosts[1] (b.example).secrets[0] (T)"), "{err}");
        assert!(err.contains("already"), "{err}");
        assert!(!err.contains("sk-dup"), "{err}");
    }

    #[test]
    fn load_errors_never_quote_the_file() {
        for (toml, line) in [
            // A custom error whose span covers the whole inline table.
            (
                "sandbox.network = { hosts = [{ host = \"*\", secrets = [{ value = \"sk-inline\" }] }] }",
                "line 1:",
            ),
            // A syntax error on the line that holds the value.
            (
                "[[sandbox.network.hosts.secrets]]\nvalue = \"sk-unterminated",
                "line 2:",
            ),
        ] {
            let err = load_error(toml);
            assert!(!err.contains("sk-"), "{err}");
            assert!(err.contains("org.toml"), "{err}");
            assert!(err.contains(line), "{line} {err}");
        }
    }
}
