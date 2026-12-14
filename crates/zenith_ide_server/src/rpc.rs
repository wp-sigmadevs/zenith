//! JSON-RPC 2.0 core. Pure: no I/O, no workspace access. Tool calls are routed out, not run.

use serde_json::{Value, json};
use std::sync::Arc;

/// The MCP revision the server speaks. Clients that ask for another one are told this one.
pub const PROTOCOL_VERSION: &str = "2025-03-26";

/// The tools the server offers. Only `getDiagnostics` and `openFile` take arguments (see [`input_schema`]).
pub const TOOLS: [(&str, &str); 6] = [
    (
        "getCurrentSelection",
        "The selection or cursor of the active editor",
    ),
    (
        "getDiagnostics",
        "Language server diagnostics for one file URI, or for the project files that have any",
    ),
    (
        "getLatestSelection",
        "The most recent selection, even if its editor is no longer active",
    ),
    ("getOpenEditors", "The open editor tabs"),
    ("getWorkspaceFolders", "The workspace folders"),
    (
        "openFile",
        "Open a project file in the editor and optionally select text in it",
    ),
];

/// The JSON schema of a tool's arguments.
fn input_schema(name: &str) -> Value {
    match name {
        "getDiagnostics" => json!({"type": "object", "properties": {"uri": {"type": "string"}}}),
        "openFile" => json!({
            "type": "object",
            "properties": {
                "filePath": {"type": "string"},
                "preview": {"type": "boolean"},
                "startText": {"type": "string"},
                "endText": {"type": "string"},
                "selectToEndOfLine": {"type": "boolean"},
                "makeFrontmost": {"type": "boolean"},
            },
            "required": ["filePath"],
        }),
        _ => json!({"type": "object", "properties": {}}),
    }
}

/// What the connection does with one inbound message.
#[derive(Debug, PartialEq)]
pub enum Route {
    /// Send this reply.
    Reply(Value),
    /// The client's first message: send `reply`, then ask the user about `client`.
    Hello { reply: Value, client: Arc<str> },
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

/// An "Invalid Request" error for `id` with its own message (the HTTP transport's refusals).
pub fn invalid(id: Value, message: &str) -> Value {
    error(id, -32600, message)
}

/// The reply to a call from a client the user refused.
pub fn denied(id: Value) -> Value {
    error(id, -32001, "Denied by the user")
}

/// The reply to a call that cannot wait for consent: the hold is full.
pub fn too_many_held(id: Value) -> Value {
    error(id, -32000, "Too many calls waiting for approval")
}

/// Characters that hide, join or reorder text, dropped from names the client reports: Unicode
/// categories Cf, Zl and Zp (hand-listed: no category table is in the tree) and the
/// default-ignorable fillers and variation selectors that Cf leaves out.
fn invisible(c: char) -> bool {
    matches!(c,
        '\u{AD}' | '\u{34F}' | '\u{600}'..='\u{605}' | '\u{61C}' | '\u{6DD}' | '\u{70F}'
        | '\u{890}'..='\u{891}' | '\u{8E2}' | '\u{115F}' | '\u{1160}' | '\u{180E}'
        | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}'
        | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF9}'..='\u{FFFB}'
        | '\u{110BD}' | '\u{110CD}' | '\u{13430}'..='\u{1343F}' | '\u{1BCA0}'..='\u{1BCA3}'
        | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E007F}' | '\u{E0100}'..='\u{E01EF}')
}

/// The name a client reports, safe to show to the user: no control or invisible characters, at
/// most 64 characters, trimmed; "unknown client" when nothing is left.
pub fn client_name(raw: Option<&str>) -> Arc<str> {
    let name: String = raw
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !invisible(*c))
        .take(64)
        .collect();
    match name.trim() {
        "" => Arc::from("unknown client"),
        name => Arc::from(name),
    }
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

fn result(id: Value, result: Value) -> Route {
    Route::Reply(ok(id, result))
}

fn text_result(text: &str, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

/// The reply to a tool call: the payload as JSON text in one text block (a string payload is sent
/// as it is).
pub fn tool_reply(id: Value, payload: &Value) -> Value {
    // A payload that is already an MCP result (see [`mcp_result`]) is sent as such, and only its
    // `content` and `isError`: anything else it carries (a log reason) stays on this side.
    if let (Some(content), Some(is_error)) = (
        payload.get("content").filter(|content| content.is_array()),
        payload.get("isError").filter(|flag| flag.is_boolean()),
    ) {
        return json!({"jsonrpc":"2.0","id":id,"result":{"content":content,"isError":is_error}});
    }
    let text = payload
        .as_str()
        .map_or_else(|| payload.to_string(), str::to_owned);
    json!({"jsonrpc":"2.0","id":id,"result":text_result(&text, false)})
}

/// A tool payload that is a whole MCP result: one text block per entry of `texts`. [`tool_reply`]
/// sends it as it is.
pub fn mcp_result(texts: &[&str], is_error: bool) -> Value {
    let content: Vec<Value> = texts
        .iter()
        .map(|text| json!({"type": "text", "text": text}))
        .collect();
    json!({"content": content, "isError": is_error})
}

/// A server-to-client notification, ready to send as a text frame.
pub fn notification(method: &str, params: Value) -> Arc<str> {
    json!({"jsonrpc":"2.0","method":method,"params":params})
        .to_string()
        .into()
}

/// Whether `tools/call` may run `name`. Tests also reach the test wait tool through a socket.
fn routable(name: &str) -> bool {
    #[cfg(test)]
    if name == crate::waits::TEST_WAIT {
        return true;
    }
    TOOLS.iter().any(|(known, _)| *known == name)
}

/// Whether `method` is a notification the server never answers, even when the message carries an
/// `id`: the client says it is ready.
pub fn is_notification(method: &str) -> bool {
    matches!(method, "ide_connected" | "notifications/initialized")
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
    if is_notification(method) {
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
        "initialize" => Route::Hello {
            reply: ok(
                id,
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "zenith", "version": env!("CARGO_PKG_VERSION")},
                }),
            ),
            client: client_name(
                message
                    .pointer("/params/clientInfo/name")
                    .and_then(Value::as_str),
            ),
        },
        "ping" => result(id, json!({})),
        "tools/list" => result(
            id,
            json!({"tools": TOOLS.map(|(name, description)| json!({
                "name": name,
                "description": description,
                "inputSchema": input_schema(name),
            }))}),
        ),
        "tools/call" => {
            let params = message.get("params");
            let name = params.and_then(|p| p.get("name")).and_then(Value::as_str);
            match name.filter(|name| routable(name)) {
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
