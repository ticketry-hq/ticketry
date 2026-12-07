//! T3's Effect RPC JSON frames as plain types. No socket code.
//!
//! Client frames: `Request {id, tag, payload, headers: []}`, `Ack {requestId}`,
//! `Interrupt {requestId, interruptors: []}` and `Pong`. Server frames:
//! `Exit {requestId, exit}`, `Chunk {requestId, values}`, `Ping`, `Pong` and
//! `Defect`; anything else decodes to `Unknown`. Request ids are strings. An
//! exit's `cause[]` is an open list: `Fail {error}`, `Die {defect}`,
//! `Interrupt`, and anything newer decodes to `Unknown` (protocol.md §3).

use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ClientFrame {
    Request {
        id: String,
        tag: String,
        payload: Value,
    },
    Ack {
        request_id: String,
    },
    Interrupt {
        request_id: String,
    },
    Pong,
}

impl ClientFrame {
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::Request { id, tag, payload } => json!({
                "_tag": "Request", "id": id, "tag": tag, "payload": payload, "headers": []
            }),
            Self::Ack { request_id } => json!({"_tag": "Ack", "requestId": request_id}),
            Self::Interrupt { request_id } => {
                json!({"_tag": "Interrupt", "requestId": request_id, "interruptors": []})
            }
            Self::Pong => json!({"_tag": "Pong"}),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ExitCause {
    /// A typed error: its `_tag` and `message` name it.
    Fail(Value),
    /// An untyped defect, such as a payload missing a key.
    Die(String),
    Interrupt,
    Unknown(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Exit {
    Success(Value),
    Failure(Vec<ExitCause>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ServerFrame {
    Exit {
        request_id: String,
        exit: Exit,
    },
    Chunk {
        request_id: String,
        values: Vec<Value>,
    },
    Ping,
    Pong,
    Defect(Value),
    Unknown(String),
}

fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn decode_cause(cause: &Value) -> ExitCause {
    match cause["_tag"].as_str() {
        Some("Fail") => ExitCause::Fail(cause["error"].clone()),
        Some("Die") => ExitCause::Die(match &cause["defect"] {
            Value::String(defect) => defect.clone(),
            other => other.to_string(),
        }),
        Some("Interrupt") => ExitCause::Interrupt,
        _ => ExitCause::Unknown(cause.clone()),
    }
}

fn decode_exit(exit: &Value) -> Option<Exit> {
    match exit["_tag"].as_str()? {
        "Success" => Some(Exit::Success(
            exit.get("value").cloned().unwrap_or(Value::Null),
        )),
        "Failure" => {
            let causes = match &exit["cause"] {
                Value::Array(causes) => causes.iter().map(decode_cause).collect(),
                Value::Null => Vec::new(),
                single => vec![decode_cause(single)],
            };
            Some(Exit::Failure(causes))
        }
        _ => None,
    }
}

impl ServerFrame {
    /// `None` only for text that is not a JSON object.
    pub(crate) fn decode(frame: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(frame).ok()?;
        if !value.is_object() {
            return None;
        }
        let tag = value["_tag"].as_str().unwrap_or_default().to_owned();
        let unknown = || Some(Self::Unknown(tag.clone()));
        match tag.as_str() {
            "Exit" => {
                let (Some(request_id), Some(exit)) =
                    (text(&value["requestId"]), decode_exit(&value["exit"]))
                else {
                    return unknown();
                };
                Some(Self::Exit { request_id, exit })
            }
            "Chunk" => {
                let Some(request_id) = text(&value["requestId"]) else {
                    return unknown();
                };
                let values = value["values"].as_array().cloned().unwrap_or_default();
                Some(Self::Chunk { request_id, values })
            }
            "Ping" => Some(Self::Ping),
            "Pong" => Some(Self::Pong),
            "Defect" => Some(Self::Defect(value["defect"].clone())),
            _ => unknown(),
        }
    }
}

#[cfg(test)]
#[path = "rpc_envelope_tests.rs"]
mod tests;
