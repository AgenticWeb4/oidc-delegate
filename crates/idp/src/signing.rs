use crate::state::{CLIENT, Grant, random};
use chrono::{Duration, Utc};
use openidconnect::{
    AccessToken, Audience, EmptyAdditionalClaims, EndUserEmail, EndUserName, IssuerUrl,
    JsonWebKeyId, Nonce, StandardClaims, SubjectIdentifier, core::*,
};
use rsa::{
    RsaPrivateKey,
    pkcs1::{EncodeRsaPrivateKey, LineEnding},
};

pub fn generate() -> anyhow::Result<CoreRsaPrivateSigningKey> {
    let key = RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048)?;
    let pem = key.to_pkcs1_pem(LineEnding::LF)?;
    CoreRsaPrivateSigningKey::from_pem(&pem, Some(JsonWebKeyId::new(random())))
        .map_err(anyhow::Error::msg)
}

pub fn issue(
    issuer: &str,
    key: &CoreRsaPrivateSigningKey,
    grant: Grant,
    access: &AccessToken,
) -> anyhow::Result<CoreIdToken> {
    let user = grant.user;
    let mut profile = StandardClaims::new(SubjectIdentifier::new(user.sub.into()));
    for scope in grant.request.scope.split_whitespace() {
        match scope {
            "profile" => {
                profile = profile.set_name(Some(EndUserName::new(user.name.into()).into()))
            }
            "email" => profile = profile.set_email(Some(EndUserEmail::new(user.email.into()))),
            _ => {}
        }
    }
    let now = Utc::now();
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(issuer.into())?,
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
        key,
        CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
        Some(access),
        None,
    )?)
}
