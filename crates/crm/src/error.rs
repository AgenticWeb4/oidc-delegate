use axum::Json;
use axum::http::{StatusCode as Status, header::WWW_AUTHENTICATE};
use axum::response::{IntoResponse, Response};
use serde_json::json;

pub fn error(status: Status, reason: &str) -> Response {
    (status, Json(json!({"error":reason}))).into_response()
}

pub enum TokenError {
    Missing,
    Invalid,
}

impl IntoResponse for TokenError {
    fn into_response(self) -> Response {
        let (reason, challenge) = match self {
            Self::Missing => ("missing_token", r#"Bearer realm="crm""#),
            Self::Invalid => ("invalid_token", r#"Bearer error="invalid_token""#),
        };
        (
            [(WWW_AUTHENTICATE, challenge)],
            error(Status::UNAUTHORIZED, reason),
        )
            .into_response()
    }
}

pub fn forbidden(scope: &str) -> Response {
    let challenge = format!(r#"Bearer error="insufficient_scope", scope="{scope}""#);
    (
        [(WWW_AUTHENTICATE, challenge)],
        error(Status::FORBIDDEN, "insufficient_scope"),
    )
        .into_response()
}
