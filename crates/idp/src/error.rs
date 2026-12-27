use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use thiserror::Error;
#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid_request")]
    Request,
    #[error("invalid_grant")]
    Grant,
    #[error("unsupported_grant_type")]
    Unsupported,
    #[error("server_error")]
    Server,
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Server => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::BAD_REQUEST,
        };
        (status, Json(serde_json::json!({"error":self.to_string()}))).into_response()
    }
}
