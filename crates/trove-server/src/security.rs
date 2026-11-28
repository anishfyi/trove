use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;
use crate::AppState;

pub const CSP: &str = "default-src 'self'; script-src 'self'; \
    style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; \
    img-src 'self' data:; \
    connect-src 'self' http://127.0.0.1:* http://localhost:* http://[::1]:*; \
    font-src 'self' https://fonts.gstatic.com; \
    object-src 'none'; base-uri 'self'; form-action 'self'; \
    frame-ancestors 'none'";

pub const ALLOW_METHODS: &str = "GET, POST, PUT, PATCH, DELETE, OPTIONS";
pub const ALLOW_HEADERS: &str = "Content-Type, Authorization, Accept";

static ACCESS_CONTROL_ALLOW_PRIVATE_NETWORK: HeaderName =
    HeaderName::from_static("access-control-allow-private-network");

/// Constant-time byte slice equality check for bearer tokens.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Checks whether an `Origin` header is an authorized CORS/PNA origin:
/// - `https://trove.velofy.co`
/// - Loopback origins (`localhost`, `127.0.0.1`, `[::1]`, any port, `http` or `https`)
/// - Same-origin (`http://{host}` or `https://{host}`)
pub fn is_allowed_origin(origin: &str, host: &str) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return false;
    }
    if trimmed.eq_ignore_ascii_case("https://trove.velofy.co") {
        return true;
    }
    if trimmed.eq_ignore_ascii_case(&format!("http://{host}"))
        || trimmed.eq_ignore_ascii_case(&format!("https://{host}"))
    {
        return true;
    }
    is_loopback_origin(trimmed)
}

fn is_loopback_origin(origin: &str) -> bool {
    let rest = if let Some(r) = origin.strip_prefix("http://") {
        r
    } else if let Some(r) = origin.strip_prefix("https://") {
        r
    } else {
        return false;
    };

    // Disallow paths, queries, fragments, or userinfo in Origin.
    if rest.contains('/') || rest.contains('?') || rest.contains('#') || rest.contains('@') {
        return false;
    }

    if let Some(after_bracket) = rest.strip_prefix("[::1]") {
        return after_bracket.is_empty()
            || after_bracket
                .strip_prefix(':')
                .is_some_and(|p| p.parse::<u16>().is_ok());
    }

    let (hostname, port_opt) = match rest.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    if let Some(port) = port_opt {
        if port.parse::<u16>().is_err() {
            return false;
        }
    }
    hostname.eq_ignore_ascii_case("localhost") || hostname == "127.0.0.1"
}

fn validate_host(state: &AppState, req: &Request) -> Result<String, ApiError> {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(str::trim)
        .filter(|h| !h.is_empty() && !h.chars().any(|c| c.is_control() || c.is_whitespace()))
        .ok_or_else(|| ApiError::forbidden("unexpected host"))?;

    if state.enforce_host_allowlist
        && !state
            .allowed_hosts
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(host))
    {
        return Err(ApiError::forbidden("unexpected host"));
    }

    Ok(host.to_string())
}

fn check_bearer_auth(state: &AppState, req: &Request) -> Result<(), ApiError> {
    let Some(expected) = state.effective_auth_token() else {
        return Ok(());
    };
    if !req.uri().path().starts_with("/api/") {
        return Ok(());
    }
    let header_val = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    let provided = header_val
        .split_once(' ')
        .and_then(|(scheme, tok)| {
            if scheme.eq_ignore_ascii_case("bearer") {
                Some(tok.trim())
            } else {
                None
            }
        })
        .unwrap_or_default();

    if provided.is_empty() || !constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
        return Err(ApiError::unauthorized("missing or invalid bearer token"));
    }
    Ok(())
}

fn check_mutation_headers(req: &Request, host: &str) -> Result<(), ApiError> {
    let method = req.method();
    if method == Method::GET || method == Method::HEAD || method == Method::OPTIONS {
        return Ok(());
    }
    let headers = req.headers();
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("application/json")
    {
        return Err(ApiError::unsupported_media_type(
            "mutations require an application/json body",
        ));
    }
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !is_allowed_origin(origin, host) {
            return Err(ApiError::forbidden("cross-origin mutation rejected"));
        }
    }
    Ok(())
}

fn apply_security_headers(response: &mut Response, allowed_origin: Option<&str>) {
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if let Some(origin) = allowed_origin {
        if let Ok(val) = HeaderValue::from_str(origin) {
            h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
            h.insert(
                ACCESS_CONTROL_ALLOW_PRIVATE_NETWORK.clone(),
                HeaderValue::from_static("true"),
            );
            h.insert(
                header::VARY,
                HeaderValue::from_static("Origin, Access-Control-Request-Private-Network"),
            );
        }
    }
}

pub async fn security_guard(
    State(state): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let origin_header = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);

    let host = match validate_host(&state, &req) {
        Ok(h) => h,
        Err(err) => {
            let mut resp = err.into_response();
            apply_security_headers(&mut resp, None);
            return resp;
        }
    };

    let allowed_origin = origin_header
        .as_deref()
        .filter(|orig| is_allowed_origin(orig, &host))
        .map(ToOwned::to_owned);

    // Handle CORS & Chrome Private Network Access OPTIONS preflight before routing/auth.
    if req.method() == Method::OPTIONS {
        if origin_header.is_some() && allowed_origin.is_none() {
            let mut resp = ApiError::forbidden("cross-origin preflight rejected").into_response();
            apply_security_headers(&mut resp, None);
            return resp;
        }
        let mut resp = StatusCode::NO_CONTENT.into_response();
        let h = resp.headers_mut();
        h.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static(ALLOW_METHODS),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static(ALLOW_HEADERS),
        );
        h.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static("600"),
        );
        h.insert(
            ACCESS_CONTROL_ALLOW_PRIVATE_NETWORK.clone(),
            HeaderValue::from_static("true"),
        );
        apply_security_headers(&mut resp, allowed_origin.as_deref());
        return resp;
    }

    if let Err(err) = check_bearer_auth(&state, &req) {
        let mut resp = err.into_response();
        apply_security_headers(&mut resp, allowed_origin.as_deref());
        return resp;
    }

    if let Err(err) = check_mutation_headers(&req, &host) {
        let mut resp = err.into_response();
        apply_security_headers(&mut resp, allowed_origin.as_deref());
        return resp;
    }

    let mut response = next.run(req).await;
    apply_security_headers(&mut response, allowed_origin.as_deref());
    response
}
