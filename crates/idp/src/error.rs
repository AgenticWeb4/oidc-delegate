use axum::{Json, http::StatusCode};
use serde_json::{Value, json};

pub type Error = (StatusCode, Json<Value>);
pub fn invalid(reason: &str) -> Error {
    (StatusCode::BAD_REQUEST, Json(json!({"error":reason})))
}
pub fn server(_: impl std::fmt::Debug) -> Error {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error":"server_error"})),
    )
}
