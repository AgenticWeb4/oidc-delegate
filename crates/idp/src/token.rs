use crate::{
    error::Error,
    signing,
    state::{App, random},
};
use axum::{Form, Json, extract::State};
use openidconnect::{AccessToken, PkceCodeChallenge, PkceCodeVerifier};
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
    let Form(req) = form.map_err(|_| Error::Request)?;
    if req.grant_type != "authorization_code" {
        return Err(Error::Unsupported);
    }
    let secret = req.code_verifier;
    if !(43..=128).contains(&secret.len())
        || !secret
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c))
    {
        return Err(Error::Grant);
    }
    let challenge = PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(secret));
    let grant = app
        .codes
        .take_if(&req.code, |grant| {
            let original = &grant.request;
            original.client_id == req.client_id
                && original.redirect_uri == req.redirect_uri
                && bool::from(
                    original
                        .code_challenge
                        .as_bytes()
                        .ct_eq(challenge.as_str().as_bytes()),
                )
        })
        .ok_or(Error::Grant)?;
    let access = AccessToken::new(random());
    let id = signing::issue(&app.issuer, &app.key, grant, &access).map_err(|_| Error::Server)?;
    tracing::info!("PKCE 校验通过，已签发 AT 和 ID Token");
    Ok(Json(
        json!({"access_token":access.secret(),"id_token":id.to_string(),"token_type":"Bearer","expires_in":900}),
    ))
}
