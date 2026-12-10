use serde::{Deserialize, Serialize};

pub const MAX_DOM_SNAPSHOT_BYTES: usize = 32 * 1024;
pub const MAX_CONSOLE_ENTRIES: usize = 200;

/// Pass this message as a JSON object to `window.__covalosBrowserBridge.dispatch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserRequest {
    pub id: String,
    #[serde(flatten)]
    pub command: BrowserCommand,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum BrowserCommand {
    ReadDom,
    FindElements { selector: String },
    Click { selector: String },
    TypeText { selector: String, text: String },
    WaitForSelector { selector: String, timeout_ms: u32 },
    DrainConsole,
}

/// The JSON object received through the WebView's IPC handler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserResponse {
    pub id: String,
    #[serde(flatten)]
    pub event: BrowserEvent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum BrowserEvent {
    DomSnapshot {
        text: String,
        elements: Vec<InteractiveElement>,
        truncated: bool,
    },
    ActionResult {
        ok: bool,
        message: Option<String>,
    },
    ConsoleEntry {
        level: ConsoleLevel,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractiveElement {
    pub selector: String,
    pub tag: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsoleLevel {
    Warn,
    Error,
}
