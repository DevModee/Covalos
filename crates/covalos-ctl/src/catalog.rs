//! Typed commands and their named-parameter JSON Schemas.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitDirection {
    Horizontal,
    Vertical,
}

/// A tool descriptor shared by control-plane hosts and MCP clients.
#[derive(Debug, Serialize)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

trait Parameter {
    const REQUIRED: bool = true;

    fn schema() -> Value;
}

impl Parameter for String {
    fn schema() -> Value {
        json!({"type": "string"})
    }
}

impl Parameter for bool {
    fn schema() -> Value {
        json!({"type": "boolean"})
    }
}

impl Parameter for u32 {
    fn schema() -> Value {
        json!({"type": "integer", "minimum": 0, "maximum": u32::MAX})
    }
}

impl Parameter for Vec<String> {
    fn schema() -> Value {
        json!({"type": "array", "items": String::schema()})
    }
}

impl Parameter for SplitDirection {
    fn schema() -> Value {
        json!({"type": "string", "enum": ["horizontal", "vertical"]})
    }
}

impl<T: Parameter> Parameter for Option<T> {
    const REQUIRED: bool = false;

    fn schema() -> Value {
        json!({"anyOf": [T::schema(), {"type": "null"}]})
    }
}

fn tool(
    name: &'static str,
    description: &'static str,
    fields: &[(&str, bool, Value, &str)],
) -> ToolSpec {
    let properties: Map<String, Value> = fields
        .iter()
        .map(|(name, _, schema, description)| {
            let mut schema = schema.clone();
            schema["description"] = json!(description);
            ((*name).to_owned(), schema)
        })
        .collect();
    let required: Vec<_> = fields
        .iter()
        .filter_map(|(name, required, _, _)| required.then_some(name))
        .collect();
    ToolSpec {
        name,
        description,
        input_schema: json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }),
    }
}

// Each declaration defines the wire name, the host's Rust type, and the tool schema.
macro_rules! commands {
    ($($variant:ident => $method:literal, $description:literal {
        $($field:ident: $ty:ty => $field_description:literal),* $(,)?
    }),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
        #[serde(tag = "method", content = "params", deny_unknown_fields)]
        pub enum Command {
            $(
                #[serde(rename = $method)]
                $variant { $($field: $ty),* },
            )+
        }

        impl Command {
            pub fn method(&self) -> &'static str {
                match self {
                    $(Self::$variant { .. } => $method,)+
                }
            }
        }

        /// Returns every control-plane method in registration order.
        pub fn catalog() -> &'static [ToolSpec] {
            static CATALOG: OnceLock<Vec<ToolSpec>> = OnceLock::new();
            CATALOG.get_or_init(|| vec![$(
                tool($method, $description, &[$(
                    (stringify!($field), <$ty as Parameter>::REQUIRED,
                     <$ty as Parameter>::schema(), $field_description),
                )*]),
            )+])
        }
    };
}

commands! {
    WindowList => "window_list", "List VDE windows" {},
    WorkspaceList => "workspace_list", "List VDE workspaces" {
        window_id: Option<String> => "Filter by window ID",
    },
    PaneSplit => "pane_split", "Split an existing pane" {
        pane_id: String => "Pane to split",
        direction: SplitDirection => "Split orientation",
    },
    EditorOpen => "editor_open", "Open a file in the editor" {
        path: String => "File path",
        workspace_id: Option<String> => "Workspace in which to resolve and open the path",
    },
    EditorRead => "editor_read", "Read an open editor buffer" {
        editor_id: String => "Editor ID",
    },
    ChatList => "chat_list", "List VDE chats" {
        workspace_id: Option<String> => "Filter by workspace ID",
    },
    ChatSplit => "chat_split", "Create a chat in a split pane" {
        pane_id: Option<String> => "Pane to split, defaulting to the active pane",
        direction: Option<SplitDirection> => "Split orientation",
    },
    ChatSend => "chat_send", "Send a message to a chat" {
        chat_id: String => "Chat ID",
        message: String => "Message text",
    },
    ChatStatus => "chat_status", "Get the status of a chat" {
        chat_id: String => "Chat ID",
    },
    ChatTranscript => "chat_transcript", "Read the transcript of a chat" {
        chat_id: String => "Chat ID",
    },
    ChatCancel => "chat_cancel", "Cancel the active turn in a chat" {
        chat_id: String => "Chat ID",
    },
    ChatAgent => "chat_agent", "Set the agent for a chat" {
        chat_id: String => "Chat ID",
        agent: String => "Agent identifier",
    },
    ChatModel => "chat_model", "Set the model for a chat" {
        chat_id: String => "Chat ID",
        model: String => "Model identifier",
    },
    ChatEffort => "chat_effort", "Set the reasoning effort for a chat" {
        chat_id: String => "Chat ID",
        effort: String => "Host-supported effort level",
    },
    GitStatus => "git_status", "Get the Git status of a workspace" {
        workspace_id: String => "Workspace containing the repository",
    },
    GitDiff => "git_diff", "Get a Git diff for a workspace" {
        workspace_id: String => "Workspace containing the repository",
        path: Option<String> => "Limit the diff to a repository-relative path",
        staged: Option<bool> => "Show staged changes when true",
    },
    WorktreeList => "worktree_list", "List worktrees for a repository" {
        workspace_id: String => "Workspace containing the repository",
    },
    WorktreeCreate => "worktree_create", "Create a Git worktree" {
        workspace_id: String => "Workspace containing the repository",
        path: String => "New worktree path",
        branch: Option<String> => "Branch to check out",
    },
    WorktreeRemove => "worktree_remove", "Remove a Git worktree" {
        workspace_id: String => "Workspace containing the repository",
        path: String => "Worktree path",
    },
    TerminalStart => "terminal_start", "Start a process in a VDE terminal" {
        workspace_id: Option<String> => "Workspace in which to start the process",
        program: String => "Executable to start",
        args: Option<Vec<String>> => "Arguments passed to the executable",
    },
    TerminalRead => "terminal_read", "Read terminal output" {
        terminal_id: String => "Terminal ID",
        offset: Option<u32> => "Output byte offset",
    },
    TerminalInterrupt => "terminal_interrupt", "Interrupt a terminal process" {
        terminal_id: String => "Terminal ID",
    },
    BrowserTabs => "browser_tabs", "List VDE browser tabs" {},
    BrowserOpen => "browser_open", "Open a URL in the VDE browser" {
        url: String => "URL to open",
        tab_id: Option<String> => "Existing tab to navigate",
    },
    BrowserRead => "browser_read", "Read a VDE browser tab" {
        tab_id: String => "Browser tab ID",
    },
    BrowserClick => "browser_click", "Click an element in a VDE browser tab" {
        tab_id: String => "Browser tab ID",
        selector: String => "CSS selector for the element to click",
    },
    BrowserConsole => "browser_console", "Read a VDE browser tab's console messages" {
        tab_id: String => "Browser tab ID",
    },
}
