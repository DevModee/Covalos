use std::{collections::BTreeMap, path::PathBuf, process::Command};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{ProviderKind, launch::Sandbox};

const MAX_MANIFEST: usize = 12_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connectors {
    pub servers: BTreeMap<String, Server>,
    pub plugins: Vec<Plugin>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plugin {
    pub path: PathBuf,
    pub enabled: bool,
    #[serde(default)]
    pub artwork: Artwork,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub artwork: Artwork,
    #[serde(flatten)]
    pub connection: Connection,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Artwork {
    pub source: Option<String>,
    pub banner: Option<String>,
}

impl Artwork {
    pub fn from_metadata(value: &Value) -> Self {
        let metadata = value.get("artwork").unwrap_or(value);
        let source = metadata["source"]
            .as_str()
            .or_else(|| metadata["repository"].as_str())
            .or_else(|| metadata["repository"]["url"].as_str())
            .or_else(|| metadata["homepage"].as_str());
        let banner = metadata["banner"]
            .as_str()
            .or_else(|| metadata["image"].as_str());
        Self {
            source: source.map(str::to_owned),
            banner: banner.map(str::to_owned),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Connection {
    Stdio {
        command: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
    },
    Remote {
        url: String,
        #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
        transport: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        headers: BTreeMap<String, String>,
    },
}

pub fn roblox() -> Option<Server> {
    let (command, args) = if cfg!(target_os = "macos") {
        (
            "/Applications/RobloxStudio.app/Contents/MacOS/StudioMCP",
            vec![],
        )
    } else if cfg!(windows) {
        (
            "cmd.exe",
            vec!["/c".into(), r"%LOCALAPPDATA%\Roblox\mcp.bat".into()],
        )
    } else {
        return None;
    };
    Some(Server {
        enabled: false,
        artwork: Artwork {
            source: Some("https://github.com/Roblox/creator-docs".into()),
            banner: Some("https://avatars.githubusercontent.com/u/4195619?v=4".into()),
        },
        connection: Connection::Stdio {
            command: command.into(),
            args,
            env: BTreeMap::new(),
        },
    })
}

pub fn parse_manifest(input: &str) -> Result<BTreeMap<String, Server>, String> {
    if input.len() > MAX_MANIFEST {
        return Err("The MCP configuration is too large.".into());
    }
    let value: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let entries = value
        .get("mcpServers")
        .or_else(|| value.get("servers"))
        .unwrap_or(&value)
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or("Paste a JSON object with at least one named MCP server.")?;
    entries
        .iter()
        .map(|(name, value)| {
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err(format!("Invalid MCP name: {name}"));
            }
            let (command, url) = (value.get("command"), value.get("url"));
            if command.is_some() == url.is_some() {
                return Err(format!("{name}: specify either command or URL."));
            }
            let transport = value.get("type").and_then(Value::as_str);
            if !matches!(
                (command.is_some(), transport),
                (true, None | Some("stdio"))
                    | (false, None | Some("sse" | "http" | "streamable-http"))
            ) {
                return Err(format!("{name}: unsupported transport."));
            }
            let connection: Connection =
                serde_json::from_value(value.clone()).map_err(|e| format!("{name}: {e}"))?;
            match &connection {
                Connection::Stdio { command, args, .. }
                    if command.trim().is_empty()
                        || command.contains('\0')
                        || args.iter().any(|a| a.contains('\0')) =>
                {
                    return Err(format!("{name}: invalid command or arguments."));
                }
                Connection::Remote { url, .. } if !valid_url(url) => {
                    return Err(format!("{name}: use HTTPS, or HTTP on localhost."));
                }
                _ => {}
            }
            Ok((
                name.clone(),
                Server {
                    enabled: false,
                    artwork: Artwork::from_metadata(value),
                    connection,
                },
            ))
        })
        .collect()
}

fn valid_url(url: &str) -> bool {
    let authority = url
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(""))
        .unwrap_or("");
    if authority.is_empty()
        || authority.contains(['@', '\\'])
        || url.chars().any(char::is_whitespace)
    {
        return false;
    }
    url.starts_with("https://")
        || (url.starts_with("http://")
            && matches!(authority.split(':').next(), Some("localhost" | "127.0.0.1")))
}

fn toml_map(values: &BTreeMap<String, String>) -> String {
    let pairs = values
        .iter()
        .map(|(key, value)| format!("{}={}", json!(key), json!(value)))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{pairs}}}")
}

// The only interpolation supported by Covalos is an environment variable reference.
fn env_var(value: &str) -> Option<&str> {
    value.strip_prefix("${")?.strip_suffix('}').filter(|key| {
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

impl Connectors {
    pub fn insert(&mut self, entries: BTreeMap<String, Server>) -> Result<(), String> {
        if let Some(name) = entries.keys().find(|name| self.servers.contains_key(*name)) {
            return Err(format!(
                "A server named {name} already exists. Remove it before importing another."
            ));
        }
        if serde_json::to_vec(&(&self.servers, &entries)).map_or(true, |s| s.len() > MAX_MANIFEST) {
            return Err("The combined MCP configuration is too large.".into());
        }
        self.servers.extend(entries);
        Ok(())
    }

    pub fn configure_cli(&self, provider: &ProviderKind, sandbox: Sandbox, command: &mut Command) {
        if sandbox == Sandbox::ReadOnly {
            return;
        }
        let servers = self.servers.iter().filter(|(_, server)| server.enabled);
        match provider {
            ProviderKind::Codex | ProviderKind::OpenRouter => {
                for (name, server) in servers {
                    for (key, value) in server.connection.codex_fields(command) {
                        command.args(["-c", &format!("mcp_servers.{name}.{key}={value}")]);
                    }
                }
            }
            ProviderKind::ClaudeCode => {
                let servers: BTreeMap<_, _> = servers
                    .map(|(name, server)| (name, server.connection.claude_json(command)))
                    .collect();
                if !servers.is_empty() {
                    command
                        .arg("--mcp-config")
                        .arg(json!({"mcpServers": servers}).to_string());
                }
                for plugin in self.plugins.iter().filter(|p| p.enabled) {
                    command.arg("--plugin-dir").arg(&plugin.path);
                }
            }
            _ => {}
        }
    }

    pub fn acp(&self, sandbox: Sandbox, http: bool, sse: bool) -> Vec<Value> {
        if sandbox == Sandbox::ReadOnly {
            return Vec::new();
        }
        self.servers
            .iter()
            .filter(|(_, server)| server.enabled)
            .filter_map(|(name, server)| match &server.connection {
                Connection::Stdio { command, args, env } => {
                    let values: Vec<_> = env
                        .iter()
                        .filter_map(|(key, value)| {
                            Some(json!({"name": key, "value": resolved(value)?}))
                        })
                        .collect();
                    Some(json!({"name": name, "command": command, "args": args, "env": values}))
                }
                Connection::Remote {
                    url,
                    transport,
                    headers,
                } => {
                    let is_sse = transport.as_deref() == Some("sse");
                    if (is_sse && !sse) || (!is_sse && !http) {
                        return None;
                    }
                    let values: Vec<_> = headers
                        .iter()
                        .filter_map(|(key, value)| {
                            Some(json!({"name": key, "value": resolved(value)?}))
                        })
                        .collect();
                    Some(json!({"type": if is_sse { "sse" } else { "http" },
                        "name": name, "url": url, "headers": values}))
                }
            })
            .collect()
    }
}

fn resolved(value: &str) -> Option<String> {
    if let Some(key) = env_var(value) {
        std::env::var(key).ok()
    } else if let Some(key) = value.strip_prefix("Bearer ").and_then(env_var) {
        std::env::var(key)
            .ok()
            .map(|value| format!("Bearer {value}"))
    } else {
        Some(value.to_owned())
    }
}

impl Connection {
    fn claude_json(&self, child: &mut Command) -> Value {
        let forward = |values: &BTreeMap<String, String>, child: &mut Command| {
            for value in values.values() {
                if let Some(key) =
                    env_var(value).or_else(|| value.strip_prefix("Bearer ").and_then(env_var))
                    && let Some(value) = std::env::var_os(key)
                {
                    child.env(key, value);
                }
            }
        };
        match self {
            Self::Stdio { command, args, env } => {
                forward(env, child);
                json!({"type": "stdio", "command": command, "args": args, "env": env})
            }
            Self::Remote {
                url,
                transport,
                headers,
            } => {
                forward(headers, child);
                let mode = if transport.as_deref() == Some("sse") {
                    "sse"
                } else {
                    "http"
                };
                json!({"type": mode, "url": url, "headers": headers})
            }
        }
    }

    fn codex_fields(&self, child: &mut Command) -> Vec<(&'static str, String)> {
        let mut fields = vec![("enabled", "true".into())];
        match self {
            Self::Stdio { command, args, env } => {
                fields.extend([
                    ("command", json!(command).to_string()),
                    ("args", json!(args).to_string()),
                ]);
                let mut literals = BTreeMap::new();
                let mut inherited = Vec::new();
                for (key, value) in env {
                    if let Some(source) = env_var(value) {
                        if let Some(value) = std::env::var_os(source) {
                            child.env(key, value);
                            inherited.push(key);
                        }
                    } else {
                        literals.insert(key.clone(), value.clone());
                    }
                }
                fields.push(("env", toml_map(&literals)));
                fields.push(("env_vars", json!(inherited).to_string()));
            }
            Self::Remote {
                url,
                transport,
                headers,
            } => {
                if transport.as_deref() == Some("sse") {
                    return Vec::new();
                }
                fields.push(("url", json!(url).to_string()));
                let mut literals = BTreeMap::new();
                let mut inherited = BTreeMap::new();
                for (key, value) in headers {
                    if key.eq_ignore_ascii_case("authorization")
                        && let Some(variable) = value.strip_prefix("Bearer ").and_then(env_var)
                    {
                        if let Some(value) = std::env::var_os(variable) {
                            child.env(variable, value);
                        }
                        fields.push(("bearer_token_env_var", json!(variable).to_string()));
                    } else if let Some(variable) = env_var(value) {
                        if let Some(value) = std::env::var_os(variable) {
                            child.env(variable, value);
                        }
                        inherited.insert(key.clone(), variable.to_owned());
                    } else {
                        literals.insert(key.clone(), value.clone());
                    }
                }
                fields.push(("http_headers", toml_map(&literals)));
                fields.push(("env_http_headers", toml_map(&inherited)));
            }
        }
        fields
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured() -> Connectors {
        let mut config = Connectors::default();
        config.insert(parse_manifest(r#"{
            "mcpServers": {
                "studio": {"command":"StudioMCP","args":["--flag"],"enabled":true},
                "docs": {"type":"http","url":"https://example.com/mcp","headers":{"Authorization":"Bearer ${DOCS_TOKEN}"}},
                "legacy": {"type":"sse","url":"https://example.com/events"}
            }
        }"#).unwrap()).unwrap();
        assert!(config.servers.values().all(|server| !server.enabled));
        for server in config.servers.values_mut() {
            server.enabled = true;
        }
        config
    }

    #[test]
    fn validated_import_does_not_replace_an_existing_server() {
        let mut config = configured();
        for invalid in [
            r#"{"bad.name":{"command":"hello"}}"#,
            r#"{"bad":{"url":"http://example.com/mcp"}}"#,
            r#"{"bad":{"url":"http://localhost@elsewhere/mcp"}}"#,
            r#"{"bad":{"url":"https://example.com","command":"hello"}}"#,
        ] {
            assert!(parse_manifest(invalid).is_err(), "{invalid}");
        }
        assert!(
            config
                .insert(parse_manifest(r#"{"studio":{"command":"different"}}"#).unwrap())
                .is_err()
        );
        let content = serde_json::to_string(&config).unwrap();
        assert_eq!(
            serde_json::from_str::<Connectors>(&content).unwrap(),
            config
        );
    }

    #[test]
    fn routes_servers_by_provider_transport_and_editing_scope() {
        let config = configured();
        assert!(config.acp(Sandbox::ReadOnly, true, true).is_empty());
        let stdio = config.acp(Sandbox::WorkspaceWrite, false, false);
        assert_eq!(
            stdio,
            [json!({"name":"studio","command":"StudioMCP","args":["--flag"],"env":[]})]
        );
        let acp = config.acp(Sandbox::WorkspaceWrite, true, true);
        assert_eq!(acp.len(), 3);
        assert_eq!(acp[0]["type"], "http");

        let mut codex = Command::new("codex");
        config.configure_cli(&ProviderKind::Codex, Sandbox::WorkspaceWrite, &mut codex);
        let args = codex
            .get_args()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>();
        assert!(args.contains(&r#"mcp_servers.studio.command="StudioMCP""#.into()));
        assert!(args.contains(&r#"mcp_servers.docs.bearer_token_env_var="DOCS_TOKEN""#.into()));
        assert!(args.iter().all(|arg| !arg.contains("mcp_servers.legacy")));

        let mut claude = Command::new("claude");
        config.configure_cli(&ProviderKind::ClaudeCode, Sandbox::ReadOnly, &mut claude);
        assert_eq!(claude.get_args().count(), 0);
        config.configure_cli(
            &ProviderKind::ClaudeCode,
            Sandbox::WorkspaceWrite,
            &mut claude,
        );
        let mut args = claude.get_args();
        assert_eq!(args.next().unwrap(), "--mcp-config");
        let manifest: Value = serde_json::from_str(args.next().unwrap().to_str().unwrap()).unwrap();
        assert_eq!(manifest["mcpServers"]["legacy"]["type"], "sse");
    }
}
