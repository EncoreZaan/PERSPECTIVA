//! What to write in the settings of each AI client so that it finds this server. Nothing is changed
//! on the computer: the text is printed for the person to paste.

use serde_json::{Value, json};

/// How the client reaches the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// The client starts this program itself.
    Program(String),
    /// The client joins a running application at this address.
    Address(String),
}

pub struct Client {
    pub key: &'static str,
    pub name: &'static str,
    /// Where the text goes.
    pub place: &'static str,
    text: fn(&Link) -> String,
}

fn pretty(v: &Value) -> String {
    // `{:#}` on a JSON value indents it.
    format!("{v:#}")
}

/// The `mcpServers` object most clients share; `url` names the field an address goes in.
fn servers(link: &Link, url: &str) -> String {
    let entry = match link {
        Link::Program(p) => json!({ "command": p, "args": [] }),
        Link::Address(a) => json!({ url: a }),
    };
    pretty(&json!({ "mcpServers": { "perspectiva": entry } }))
}

fn quoted(s: &str) -> String {
    Value::from(s).to_string()
}

pub const CLIENTS: &[Client] = &[
    Client {
        key: "claude-code",
        name: "Claude Code",
        place: "run in a terminal",
        text: |l| match l {
            Link::Program(p) => format!("claude mcp add --scope user perspectiva -- {}", quoted(p)),
            Link::Address(a) => format!("claude mcp add --scope user --transport http perspectiva {a}"),
        },
    },
    Client {
        key: "claude-desktop",
        name: "Claude Desktop",
        place: "claude_desktop_config.json (Settings > Developer > Edit Config). Starts programs only.",
        text: |l| servers(l, "url"),
    },
    Client {
        key: "antigravity",
        name: "Antigravity",
        place: "mcp_config.json (Agent panel > MCP Servers > Manage > View raw config)",
        text: |l| servers(l, "serverUrl"),
    },
    Client {
        key: "opencode",
        name: "OpenCode",
        place: "opencode.json of the project, or ~/.config/opencode/opencode.json",
        text: |l| {
            let entry = match l {
                Link::Program(p) => json!({ "type": "local", "command": [p], "enabled": true }),
                Link::Address(a) => json!({ "type": "remote", "url": a, "enabled": true }),
            };
            pretty(&json!({ "$schema": "https://opencode.ai/config.json", "mcp": { "perspectiva": entry } }))
        },
    },
    Client {
        key: "codex",
        name: "Codex",
        place: "~/.codex/config.toml",
        text: |l| {
            let line = match l {
                Link::Program(p) => format!("command = {}", quoted(p)),
                Link::Address(a) => format!("url = {}", quoted(a)),
            };
            format!("[mcp_servers.perspectiva]\n{line}")
        },
    },
    Client {
        key: "gemini-cli",
        name: "Gemini CLI",
        place: "~/.gemini/settings.json",
        text: |l| servers(l, "httpUrl"),
    },
    Client {
        key: "cursor",
        name: "Cursor",
        place: "~/.cursor/mcp.json, or .cursor/mcp.json of the project",
        text: |l| servers(l, "url"),
    },
    Client {
        key: "vscode",
        name: "VS Code (Copilot)",
        place: ".vscode/mcp.json of the project",
        text: |l| {
            let entry = match l {
                Link::Program(p) => json!({ "type": "stdio", "command": p }),
                Link::Address(a) => json!({ "type": "http", "url": a }),
            };
            pretty(&json!({ "servers": { "perspectiva": entry } }))
        },
    },
];

impl Client {
    pub fn text(&self, link: &Link) -> String {
        (self.text)(link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_stay_valid_with_windows_paths_and_spaces() {
        let path = r"C:\Program Files\PERSPECTIVA\perspectiva-mcp.exe";
        for c in CLIENTS {
            for link in [
                Link::Program(path.into()),
                Link::Address("http://127.0.0.1:7878/mcp".into()),
            ] {
                let text = c.text(&link);
                if text.starts_with('{') {
                    let v: Value = serde_json::from_str(&text).unwrap();
                    let entry = v
                        .pointer("/mcpServers/perspectiva")
                        .or(v.pointer("/mcp/perspectiva"));
                    let entry = entry.or(v.pointer("/servers/perspectiva")).unwrap();
                    let wanted = match &link {
                        Link::Program(p) => p,
                        Link::Address(a) => a,
                    };
                    assert!(
                        entry.to_string().contains(quoted(wanted).trim_matches('"')),
                        "{}",
                        c.key
                    );
                }
                assert!(text.contains("perspectiva"));
            }
        }
    }
}
