use http::StatusCode;
use laravel::config::Section;
use laravel::http::{IntoResponse, Json, Next, Request, Response, middleware};
use serde_json::json;

use crate::config::pulse::Pulse;

#[middleware]
pub async fn verify_exedev_access(pulse: Section<Pulse>, request: Request, next: Next) -> laravel::Result<Response> {
    if !pulse.auth_enabled() {
        return Ok(next.run(request).await);
    }

    if let Some(expected_token) = pulse
        .api_token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        && has_matching_token(&request, expected_token)
    {
        return Ok(next.run(request).await);
    }

    let email = request
        .header("x-exedev-email")
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let user_id = request
        .header("x-exedev-userid")
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let allowed = pulse.normalized_allowed_emails();

    if let (Some(email), Some(_user_id)) = (email, user_id) {
        if allowed.is_empty() || allowed.iter().any(|item| item == &email.to_ascii_lowercase()) {
            return Ok(next.run(request).await);
        }

        return Ok(forbidden_response(&request));
    }

    Ok(unauthenticated_response(&request))
}

fn has_matching_token(request: &Request, expected: &str) -> bool {
    let candidate = request.header("x-pulse-token").map(str::trim).or_else(|| {
        request
            .header("authorization")
            .and_then(|value| value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer ")))
            .map(str::trim)
    });

    candidate.is_some_and(|provided| constant_time_eq(provided.as_bytes(), expected.as_bytes()))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }

    let mut diff = 0u8;
    for (left, right) in a.iter().zip(b.iter()) {
        diff |= left ^ right;
    }
    diff == 0
}

fn wants_html_redirect(request: &Request) -> bool {
    !request.path().starts_with("/api/")
        && request.header("x-inertia").is_none()
        && request
            .header("accept")
            .is_some_and(|accept| accept.contains("text/html"))
}

fn unauthenticated_response(request: &Request) -> Response {
    if wants_html_redirect(request) {
        let target = format!("/__exe.dev/login?redirect={}", request.path());
        return StatusCode::TEMPORARY_REDIRECT
            .into_response()
            .with_header("location", target);
    }

    (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" }))).into_response()
}

fn forbidden_response(request: &Request) -> Response {
    if wants_html_redirect(request) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    (StatusCode::FORBIDDEN, Json(json!({ "error": "forbidden" }))).into_response()
}
