//! 使用独立测试密钥签发样本。修改声明的用例也要有正确签名，才能真正测到声明检查。
use super::*;
use CoreJwsSigningAlgorithm::{RsaSsaPkcs1V15Sha256 as RS256, RsaSsaPkcs1V15Sha384 as RS384};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use openidconnect::{AccessToken, ClientId, IssuerUrl, PrivateSigningKey};
use serde_json::{Value, json};
use std::sync::LazyLock;
use test_case::test_case;

static KEYS: LazyLock<idp::Keys> = LazyLock::new(|| idp::generate().unwrap());
const ISSUER: &str = "https://idp.example.test";
fn claims() -> Value {
    let now = Utc::now().timestamp();
    json!({"iss":ISSUER,"sub":"usr_001","nonce":"expected","aud":"oidc-cli","iat":now,"exp":now+300})
}
fn sign(data: Value, keys: &idp::Keys, alg: CoreJwsSigningAlgorithm) -> String {
    let claims = serde_json::from_value(data).unwrap();
    let at = AccessToken::new("original".into());
    let id = CoreIdToken::new(claims, &keys.id, alg, Some(&at), None);
    id.unwrap().to_string()
}
fn check(id: Option<String>, at: &str) -> Result<Identity> {
    let tokens =
        serde_json::from_value(json!({"token_type":"Bearer","access_token":at,"id_token":id}))?;
    let verifier = CoreIdTokenVerifier::new_public_client(
        ClientId::new("oidc-cli".into()),
        IssuerUrl::new(ISSUER.into())?,
        CoreJsonWebKeySet::new(vec![KEYS.id.as_verification_key()]),
    );
    verify(&tokens, verifier, &Nonce::new("expected".into()))
}
#[test]
fn valid_token_and_substituted_access_token() {
    let token = sign(claims(), &KEYS, RS256);
    let user = check(Some(token.clone()), "original").unwrap();
    assert_eq!(user.subject, "usr_001");
    assert!(check(Some(token), "changed").is_err());
}
#[test_case("iss",json!("https://other.example.test");"wrong_issuer")]
#[test_case("aud",json!("other");"wrong_audience")]
#[test_case("nonce",json!("other");"wrong_nonce")]
#[test_case("exp",json!(Utc::now().timestamp()-300);"expired_token")]
#[test_case("iat",json!(Utc::now().timestamp()+120);"future_issued_at")]
fn reject_claim(field: &str, value: Value) {
    let mut data = claims();
    data["iat"] = json!(Utc::now().timestamp() - 600);
    data[field] = value;
    let token = sign(data, &KEYS, RS256);
    assert!(check(Some(token), "original").is_err());
}
#[test]
fn different_signing_key() {
    let id = sign(claims(), &idp::generate().unwrap(), RS256);
    assert!(check(Some(id), "original").is_err());
}
#[test]
fn disallowed_algorithm() {
    let id = sign(claims(), &KEYS, RS384);
    assert!(check(Some(id), "original").is_err());
}
#[test]
fn missing_id_token() {
    assert!(check(None, "original").is_err());
}
#[test]
fn changed_subject_breaks_signature() {
    let id = sign(claims(), &KEYS, RS256);
    let mut parts: Vec<_> = id.split('.').map(String::from).collect();
    let payload = String::from_utf8(URL_SAFE_NO_PAD.decode(&parts[1]).unwrap()).unwrap();
    parts[1] = URL_SAFE_NO_PAD.encode(payload.replace("usr_001", "usr_002"));
    assert!(check(Some(parts.join(".")), "original").is_err());
}
