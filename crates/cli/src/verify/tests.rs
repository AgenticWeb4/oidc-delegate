//! 使用独立测试密钥签发样本。修改声明的用例也要有正确签名，才能真正测到声明检查。
use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use openidconnect::{
    AccessToken, Audience, ClientId, EmptyAdditionalClaims, IssuerUrl, PrivateSigningKey,
    StandardClaims, SubjectIdentifier,
};
use rsa::{
    RsaPrivateKey,
    pkcs1::{EncodeRsaPrivateKey, LineEnding},
};
use serde_json::json;
use std::sync::LazyLock;

fn key() -> CoreRsaPrivateSigningKey {
    let pem = RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048)
        .unwrap()
        .to_pkcs1_pem(LineEnding::LF)
        .unwrap();
    CoreRsaPrivateSigningKey::from_pem(&pem, None).unwrap()
}
static KEY: LazyLock<CoreRsaPrivateSigningKey> = LazyLock::new(key);
const ISSUER: &str = "https://idp.example.test";
const ALG: CoreJwsSigningAlgorithm = CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256;
fn claims() -> CoreIdTokenClaims {
    let now = Utc::now();
    CoreIdTokenClaims::new(
        IssuerUrl::new(ISSUER.into()).unwrap(),
        vec![Audience::new("oidc-cli".into())],
        now + Duration::minutes(5),
        now,
        StandardClaims::new(SubjectIdentifier::new("usr_001".into())),
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new("expected".into())))
}
fn sign(
    claims: CoreIdTokenClaims,
    key: &CoreRsaPrivateSigningKey,
    alg: CoreJwsSigningAlgorithm,
) -> String {
    CoreIdToken::new(
        claims,
        key,
        alg,
        Some(&AccessToken::new("original".into())),
        None,
    )
    .unwrap()
    .to_string()
}
fn check(id: Option<String>, at: &str) -> Result<Identity> {
    let tokens =
        serde_json::from_value(json!({"token_type":"Bearer","access_token":at,"id_token":id}))?;
    let verifier = CoreIdTokenVerifier::new_public_client(
        ClientId::new("oidc-cli".into()),
        IssuerUrl::new(ISSUER.into())?,
        CoreJsonWebKeySet::new(vec![KEY.as_verification_key()]),
    );
    verify(&tokens, verifier, &Nonce::new("expected".into()))
}
fn reject(sample: CoreIdTokenClaims) {
    assert!(check(Some(sign(sample, &KEY, ALG)), "original").is_err());
}
#[test]
fn valid_token_and_substituted_access_token() {
    let token = sign(claims(), &KEY, ALG);
    assert_eq!(
        check(Some(token.clone()), "original").unwrap().subject,
        "usr_001"
    );
    assert!(check(Some(token), "changed").is_err());
}
#[test]
fn wrong_issuer() {
    reject(claims().set_issuer(IssuerUrl::new("https://other.example.test".into()).unwrap()));
}
#[test]
fn wrong_audience() {
    reject(claims().set_audiences(vec![Audience::new("other".into())]));
}
#[test]
fn wrong_nonce() {
    reject(claims().set_nonce(Some(Nonce::new("other".into()))));
}
#[test]
fn expired_token() {
    reject(
        claims()
            .set_issue_time(Utc::now() - Duration::minutes(10))
            .set_expiration(Utc::now() - Duration::minutes(5)),
    );
}
#[test]
fn future_issued_at() {
    reject(claims().set_issue_time(Utc::now() + Duration::minutes(2)));
}
#[test]
fn different_signing_key() {
    assert!(check(Some(sign(claims(), &key(), ALG)), "original").is_err());
}
#[test]
fn disallowed_algorithm() {
    let id = sign(
        claims(),
        &KEY,
        CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha384,
    );
    assert!(check(Some(id), "original").is_err());
}
#[test]
fn missing_id_token() {
    assert!(check(None, "original").is_err());
}
#[test]
fn changed_subject_breaks_signature() {
    let id = sign(claims(), &KEY, ALG);
    let mut parts: Vec<_> = id.split('.').map(String::from).collect();
    let payload = String::from_utf8(URL_SAFE_NO_PAD.decode(&parts[1]).unwrap()).unwrap();
    parts[1] = URL_SAFE_NO_PAD.encode(payload.replace("usr_001", "usr_002"));
    assert!(check(Some(parts.join(".")), "original").is_err());
}
