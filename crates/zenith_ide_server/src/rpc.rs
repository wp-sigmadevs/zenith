//! JSON-RPC 2.0 core. Pure: no I/O, no workspace access. Tools arrive in chunk 06.3.

use serde_json::{Value, json};

/// The MCP revision the server speaks. Clients that ask for another one are told this one.
pub const PROTOCOL_VERSION: &str = "2025-03-26";

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

/// Answers one JSON-RPC text message; `None` for notifications and stray responses. Replies
/// never echo the request text.
pub fn handle(text: &str) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(text) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    let method = message.get("method").and_then(Value::as_str);
    let Some(method) = method.filter(|_| message.is_object()) else {
        let is_response = message.get("result").is_some() || message.get("error").is_some();
        return (!is_response || !message.is_object())
            .then(|| error(Value::Null, -32600, "Invalid Request"));
    };
    let id = message.get("id").filter(|id| !id.is_null())?.clone();
    let result = match method {
        "initialize" => json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "zenith", "version": env!("CARGO_PKG_VERSION")},
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": []}),
        "tools/call" => json!({
            "content": [{"type": "text", "text": "unknown tool"}],
            "isError": true,
        }),
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
