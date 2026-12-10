use covalos_browser_bridge::protocol::{
    BrowserCommand, BrowserEvent, BrowserRequest, BrowserResponse, ConsoleLevel, InteractiveElement,
};
use serde_json::{Value, json};

#[test]
fn commands_round_trip_with_shim_wire_names() {
    let selector = "#submit".to_owned();
    let cases = [
        (BrowserCommand::ReadDom, json!({"command": "read_dom"})),
        (
            BrowserCommand::FindElements {
                selector: selector.clone(),
            },
            json!({"command": "find_elements", "selector": "#submit"}),
        ),
        (
            BrowserCommand::Click {
                selector: selector.clone(),
            },
            json!({"command": "click", "selector": "#submit"}),
        ),
        (
            BrowserCommand::TypeText {
                selector: selector.clone(),
                text: "café\n猫".into(),
            },
            json!({"command": "type_text", "selector": "#submit", "text": "café\n猫"}),
        ),
        (
            BrowserCommand::WaitForSelector {
                selector,
                timeout_ms: 1500,
            },
            json!({"command": "wait_for_selector", "selector": "#submit", "timeout_ms": 1500}),
        ),
        (
            BrowserCommand::DrainConsole,
            json!({"command": "drain_console"}),
        ),
    ];
    for (command, mut wire) in cases {
        assert_eq!(serde_json::to_value(&command).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<BrowserCommand>(wire.clone()).unwrap(),
            command
        );
        let request = BrowserRequest {
            id: "request-1".into(),
            command,
        };
        wire["id"] = json!("request-1");
        assert_eq!(serde_json::to_value(&request).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<BrowserRequest>(wire).unwrap(),
            request
        );
    }
}

#[test]
fn events_round_trip_with_shim_wire_names() {
    let cases = [
        (
            BrowserEvent::DomSnapshot {
                text: "Submit".into(),
                elements: vec![InteractiveElement {
                    selector: "#submit".into(),
                    tag: "button".into(),
                    label: "Submit".into(),
                }],
                truncated: false,
            },
            json!({"event": "dom_snapshot", "text": "Submit", "elements": [{"selector": "#submit", "tag": "button", "label": "Submit"}], "truncated": false}),
        ),
        (
            BrowserEvent::ActionResult {
                ok: true,
                message: None,
            },
            json!({"event": "action_result", "ok": true, "message": null}),
        ),
        (
            BrowserEvent::ActionResult {
                ok: false,
                message: Some("Element is unavailable".into()),
            },
            json!({"event": "action_result", "ok": false, "message": "Element is unavailable"}),
        ),
        console_case(ConsoleLevel::Warn, "warn"),
        console_case(ConsoleLevel::Error, "error"),
    ];
    for (event, mut wire) in cases {
        assert_eq!(serde_json::to_value(&event).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<BrowserEvent>(wire.clone()).unwrap(),
            event
        );
        let response = BrowserResponse {
            id: "request-1".into(),
            event,
        };
        wire["id"] = json!("request-1");
        assert_eq!(serde_json::to_value(&response).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<BrowserResponse>(wire).unwrap(),
            response
        );
    }
}

fn console_case(level: ConsoleLevel, wire_level: &str) -> (BrowserEvent, Value) {
    (
        BrowserEvent::ConsoleEntry {
            level,
            message: "diagnostic".into(),
        },
        json!({"event": "console_entry", "level": wire_level, "message": "diagnostic"}),
    )
}
