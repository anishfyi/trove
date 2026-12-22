//! Secret Guard for `trove serve`: a write that contains a credential is refused
//! before it reaches the store, with the same detectors `trove remember` uses.
//!
//! [`refuse_secrets`] sits in front of every HTTP route that stores text, so a
//! route added to that group is covered without further work. MCP tool calls all
//! arrive at one address, so `mcp.rs` calls [`find_secret`] itself.

use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, RawPathParams, Request};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use trove_redact::first_secret;

use crate::error::ApiError;

/// Error code a client can test for.
pub const SECRET_CODE: &str = "possible_secret";

/// Middleware: refuse a request whose path or JSON body contains a secret.
pub async fn refuse_secrets(params: RawPathParams, req: Request, next: Next) -> Response {
    for (name, value) in &params {
        if let Some(message) = check_text(value, name) {
            return refusal(message).into_response();
        }
    }

    let (parts, body) = req.into_parts();
    let bytes = match Bytes::from_request(Request::from_parts(parts.clone(), body), &()).await {
        Ok(bytes) => bytes,
        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return ApiError::payload_too_large(e.body_text()).into_response()
        }
        Err(e) => return ApiError::bad_request(e.body_text()).into_response(),
    };

    // An import can be 16 MiB, so scan off the async threads. A body that is not
    // JSON cannot be stored: let the handler answer with its usual error.
    let scanned = bytes.clone();
    let found = tokio::task::spawn_blocking(move || {
        serde_json::from_slice::<Value>(&scanned)
            .ok()
            .and_then(|value| find_secret(&value))
    })
    .await;
    match found {
        Ok(None) => {
            next.run(Request::from_parts(parts, Body::from(bytes)))
                .await
        }
        Ok(Some(message)) => refusal(message).into_response(),
        Err(_) => ApiError::internal().into_response(),
    }
}

fn refusal(message: String) -> ApiError {
    ApiError {
        status: StatusCode::BAD_REQUEST,
        code: SECRET_CODE,
        message,
        www_authenticate: None,
    }
}

/// Look through every name and text in `value`. Returns the refusal message for
/// the first secret, which says where it is and never quotes it.
pub fn find_secret(value: &Value) -> Option<String> {
    walk(value, "", "")
}

fn walk(value: &Value, key: &str, at: &str) -> Option<String> {
    match value {
        Value::String(text) => check_text(text, at).or_else(|| {
            // `{"password": "..."}` only looks like a secret next to its name.
            check_text(&format!("{key}=\"{text}\""), at)
        }),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .find_map(|(i, item)| walk(item, key, &format!("{at}[{i}]"))),
        Value::Object(map) => map.iter().find_map(|(name, item)| {
            // Check the name first: it becomes part of the message below.
            check_text(name, if at.is_empty() { "a field name" } else { at }).or_else(|| {
                let path = if at.is_empty() {
                    name.clone()
                } else {
                    format!("{at}.{name}")
                };
                walk(item, name, &path)
            })
        }),
        _ => None,
    }
}

fn check_text(text: &str, at: &str) -> Option<String> {
    first_secret(text).map(|hit| {
        format!(
            "refusing: possible secret in {at}, line {} ({}); nothing was saved, send it again without the secret",
            hit.line, hit.reason
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Built at runtime so no scannable literal ships.
    fn token() -> String {
        ["ghp_", &"Ab12Cd34Ef56".repeat(3)].concat()
    }

    #[test]
    fn names_the_place_and_never_the_value() {
        let message = find_secret(&json!({
            "entries": [{ "title": "ok" }, { "body": format!("first\nuse {}", token()) }]
        }))
        .expect("refused");
        assert!(message.contains("entries[1].body, line 2"), "{message}");
        assert!(message.contains("GitHub access token"), "{message}");
        assert!(!message.contains(&token()), "{message}");
    }

    #[test]
    fn a_secret_used_as_a_name_is_not_echoed() {
        for value in [
            json!({ token(): "x" }),
            json!({ "metadata_json": { token(): { "a": "b" } } }),
        ] {
            let message = find_secret(&value).expect("refused");
            assert!(!message.contains(&token()), "{message}");
        }
    }

    #[test]
    fn a_plain_value_under_a_secret_name_is_refused() {
        let value = ["tr0ub4dor", "-and-3-horses"].concat();
        assert!(find_secret(&json!({ "metadata_json": { "db_password": value } })).is_some());
        assert!(find_secret(&json!({ "metadata_json": { "passwords": [value] } })).is_some());
        assert!(find_secret(&json!({ "metadata_json": { "note": value } })).is_none());
    }

    #[test]
    fn ordinary_notes_pass() {
        assert_eq!(
            find_secret(&json!({
                "title": "Rotate the API key each quarter",
                "content": "The password policy needs 14 characters. Token limit: 4000.\nSet `API_KEY=<your-key>`.",
                "tags": ["security", "tokens"],
                "source_url": "https://example.com/docs?id=42",
                "content_hash": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "importance": 0.5
            })),
            None
        );
    }
}
