// Only compiled into QA builds. This child exercises real pipes, permissions,
// a repeated streaming block, the watcher, disk writes and the recovery journal.
pub fn run() {
    use serde_json::{Value, json};
    use std::io::{self, BufRead, Write};
    let current = std::env::current_dir().unwrap();
    assert_eq!(current.parent(), Some(std::env::temp_dir().as_path()));
    assert!(
        current
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("covalos-qa-")
    );
    let mut lines = io::stdin().lock().lines();
    let mut read = || serde_json::from_str::<Value>(&lines.next().unwrap().unwrap()).unwrap();
    let send = |frame: Value| {
        println!("{frame}");
        io::stdout().flush().unwrap();
    };
    let init = read();
    send(
        json!({"type":"control_response","response":{"subtype":"success","request_id":init["request_id"],"response":{}}}),
    );
    let user = read();
    assert_eq!(user["type"], "user");
    // The picture goes before the text, whole.
    let content = &user["message"]["content"];
    assert_eq!(content[0]["source"]["media_type"], "image/png");
    assert!(content[1]["text"].as_str().unwrap().contains("Imágenes adjuntas: captura.png"));
    let path = current.join("src").join("descuento.ts");
    let content = "export function descuento(precio: number, porcentaje: number) {\n  if (porcentaje < 0 || porcentaje > 100) throw Error('Porcentaje inválido');\n  return precio * (1 - porcentaje / 100);\n}\n";
    let input = json!({"file_path":path,"content":content});
    let part = format!(
        r#"{{"file_path":{},"content":{}}}"#,
        json!(path),
        json!(content)
    );
    for _ in 0..2 {
        send(
            json!({"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","name":"Write","id":"qa-write"}}}),
        );
        for word in part.split_inclusive(' ') {
            send(
                json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":word}}}),
            );
            std::thread::sleep(std::time::Duration::from_millis(48));
        }
        send(
            json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":"qa-write","name":"Write","input":input}]}}),
        );
        send(json!({"type":"stream_event","event":{"type":"content_block_stop"}}));
    }
    send(
        json!({"type":"control_request","request_id":"qa-request","request":{"subtype":"can_use_tool","tool_name":"Write","input":input}}),
    );
    let response = read();
    assert_eq!(response["response"]["request_id"], "qa-request");
    let answer = &response["response"]["response"];
    if answer["behavior"] == "allow" {
        assert_eq!(answer["updatedInput"], input);
        std::fs::File::create_new(path)
            .unwrap()
            .write_all(content.as_bytes())
            .unwrap();
    }
    send(json!({"type":"result","subtype":"success","is_error":false,"result":"Listo."}));
}
