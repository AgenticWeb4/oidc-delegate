use crate::state::App;
use axum::{Json, extract::State};
use openidconnect::PrivateSigningKey;
use serde_json::{Value, json};

pub async fn configuration(State(app): State<App>) -> Json<Value> {
    let issuer = &app.issuer;
    Json(json!({
        "issuer":issuer,
        "authorization_endpoint":format!("{issuer}/authorize"),
        "token_endpoint":format!("{issuer}/token"),
        "jwks_uri":format!("{issuer}/jwks"),
        "response_types_supported":["code"],
        "grant_types_supported":["authorization_code"],
        "subject_types_supported":["public"],
        "id_token_signing_alg_values_supported":["RS256"],
        "code_challenge_methods_supported":["S256"],
        "token_endpoint_auth_methods_supported":["none"],
        "scopes_supported":crate::scopes::SCOPES.iter().map(|(name,_)| name).collect::<Vec<_>>()
    }))
}
pub async fn jwks(State(app): State<App>) -> Json<Value> {
    Json(json!({"keys":[app.key.id.as_verification_key()]}))
}
