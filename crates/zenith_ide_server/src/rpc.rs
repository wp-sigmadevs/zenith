//! JSON-RPC 2.0 core. Pure: no I/O, no workspace access. Tool calls are routed out, not run.

use serde_json::{Value, json};
use std::sync::Arc;

/// The MCP revision the server speaks. Clients that ask for another one are told this one.
pub const PROTOCOL_VERSION: &str = "2025-03-26";

/// The tools the server offers. Each takes no arguments.
pub const TOOLS: [(&str, &str); 4] = [
    (
        "getCurrentSelection",
        "The selection or cursor of the active editor",
    ),
    (
        "getLatestSelection",
        "The most recent selection, even if its editor is no longer active",
    ),
    ("getOpenEditors", "The open editor tabs"),
    ("getWorkspaceFolders", "The workspace folders"),
];

/// What the connection does with one inbound message.
#[derive(Debug, PartialEq)]
pub enum Route {
    /// Send this reply.
    Reply(Value),
    /// Nothing to send.
    Silent,
    /// The client is ready for pushed notifications.
    Ready,
    /// Run this tool on the workspace, then answer with [`tool_reply`].
    Tool {
        id: Value,
        name: String,
        args: Value,
    },
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

/// The reply to a tool call the connection has no room for.
pub fn busy(id: Value) -> Value {
    error(id, -32000, "Too many calls in flight")
}

fn result(id: Value, result: Value) -> Route {
    Route::Reply(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn text_result(text: &str, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

/// The reply to a tool call: the payload as JSON text in one text block.
pub fn tool_reply(id: Value, payload: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":text_result(&payload.to_string(), false)})
}

/// A server-to-client notification, ready to send as a text frame.
pub fn notification(method: &str, params: Value) -> Arc<str> {
    json!({"jsonrpc":"2.0","method":method,"params":params})
        .to_string()
        .into()
}

/// Routes one JSON-RPC text message. Replies never echo the request text.
pub fn route(text: &str) -> Route {
    let invalid = || Route::Reply(error(Value::Null, -32600, "Invalid Request"));
    let Ok(message) = serde_json::from_str::<Value>(text) else {
        return Route::Reply(error(Value::Null, -32700, "Parse error"));
    };
    let method = message.get("method").and_then(Value::as_str);
    let Some(method) = method.filter(|_| message.is_object()) else {
        let is_response = message.get("result").is_some() || message.get("error").is_some();
        return if is_response && message.is_object() {
            Route::Silent
        } else {
            invalid()
        };
    };
    if matches!(method, "ide_connected" | "notifications/initialized") {
        return Route::Ready;
    }
    let Some(id) = message.get("id").filter(|id| !id.is_null()) else {
        return Route::Silent;
    };
    if !(id.is_string() || id.is_i64() || id.is_u64()) {
        return invalid();
    }
    let id = id.clone();
    match method {
        "initialize" => result(
            id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "zenith", "version": env!("CARGO_PKG_VERSION")},
            }),
        ),
        "ping" => result(id, json!({})),
        "tools/list" => result(
            id,
            json!({"tools": TOOLS.map(|(name, description)| json!({
                "name": name,
                "description": description,
                "inputSchema": {"type": "object", "properties": {}},
            }))}),
        ),
        "tools/call" => {
            let params = message.get("params");
            let name = params.and_then(|p| p.get("name")).and_then(Value::as_str);
            match name.filter(|name| TOOLS.iter().any(|(known, _)| known == name)) {
                Some(name) => Route::Tool {
                    id,
                    name: name.to_string(),
                    args: params
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or_else(|| json!({})),
                },
                None => result(id, text_result("unknown tool", true)),
            }
        }
        _ => Route::Reply(error(id, -32601, "Method not found")),
    }
}
