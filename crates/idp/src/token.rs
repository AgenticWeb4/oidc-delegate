use crate::{
    access_token,
    error::{Error, invalid, server},
    signing,
    state::{App, Grant, take_if},
};
use axum::{Form, Json, extract::State};
use openidconnect::{PkceCodeChallenge, PkceCodeVerifier};
use serde::Deserialize;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

#[derive(Deserialize)]
pub struct Exchange {
    grant_type: String,
    client_id: String,
    redirect_uri: String,
    code: String,
    code_verifier: String,
}

pub async fn token(
    State(app): State<App>,
    form: Result<Form<Exchange>, axum::extract::rejection::FormRejection>,
) -> Result<Json<Value>, Error> {
    let Form(req) = form.map_err(|_| invalid("invalid_request"))?;
    if req.grant_type != "authorization_code" {
        return Err(invalid("unsupported_grant_type"));
    }
    let grant = redeem_code(&app, req)?;
    // 先签 AT，再签 IDT，才能让 IDT 的 at_hash 绑定这一次实际返回的 AT。
    let access = access_token::issue(&app, &grant).map_err(server)?;
    let id = signing::issue(&app, grant, &access).map_err(server)?;
    tracing::info!("PKCE 校验通过，已签发 AT 和 ID Token");
    Ok(Json(json!({
        "access_token": access.secret(),
        "id_token": id.to_string(),
        "token_type": "Bearer",
        "expires_in": access_token::LIFETIME
    })))
}

fn redeem_code(app: &App, req: Exchange) -> Result<Grant, Error> {
    let verifier = req.code_verifier;
    if !(43..=128).contains(&verifier.len())
        || !verifier
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c))
    {
        return Err(invalid("invalid_grant"));
    }
    let challenge = PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(verifier));
    let proof = challenge.as_str().as_bytes();
    take_if(&app.codes, &req.code, |grant| {
        let original = &grant.request;
        original.client_id == req.client_id
            && original.redirect_uri == req.redirect_uri
            && bool::from(original.code_challenge.as_bytes().ct_eq(proof))
    })
    .ok_or_else(|| invalid("invalid_grant"))
}
