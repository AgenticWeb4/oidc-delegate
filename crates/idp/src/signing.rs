use crate::state::{App, CLIENT, Grant, random};
use chrono::{Duration, Utc};
use openidconnect::{
    AccessToken, Audience, EmptyAdditionalClaims, EndUserEmail, EndUserName, IssuerUrl,
    JsonWebKeyId, Nonce, StandardClaims, SubjectIdentifier, core::*,
};
use rsa::{
    RsaPrivateKey,
    pkcs1::{EncodeRsaPrivateKey, LineEnding},
};

pub struct Keys {
    pub id: CoreRsaPrivateSigningKey,
    pub access: jsonwebtoken::EncodingKey,
    pub kid: String,
}

// 两个库共用同一把临时私钥和 kid，对外仅发布一份公钥。
pub fn generate() -> anyhow::Result<Keys> {
    let key = RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048)?;
    let pem = key.to_pkcs1_pem(LineEnding::LF)?;
    let kid = random();
    let id = CoreRsaPrivateSigningKey::from_pem(&pem, Some(JsonWebKeyId::new(kid.clone())))
        .map_err(anyhow::Error::msg)?;
    Ok(Keys {
        id,
        access: jsonwebtoken::EncodingKey::from_rsa_pem(pem.as_bytes())?,
        kid,
    })
}

pub fn issue(app: &App, grant: Grant, access: &AccessToken) -> anyhow::Result<CoreIdToken> {
    let user = grant.user;
    let requested = |scope| grant.request.scope.split_whitespace().any(|s| s == scope);
    let profile = StandardClaims::new(SubjectIdentifier::new(user.sub.into()))
        .set_name(requested("profile").then(|| EndUserName::new(user.name.into()).into()))
        .set_email(requested("email").then(|| EndUserEmail::new(user.email.into())));
    let now = Utc::now();
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(app.issuer.clone())?,
        vec![Audience::new(CLIENT.into())],
        now + Duration::minutes(5),
        now,
        profile,
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new(grant.request.nonce)));
    // 提供 AT 后，库会按签名算法生成 at_hash。
    Ok(CoreIdToken::new(
        claims,
        &app.key.id,
        CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
        Some(access),
        None,
    )?)
}
