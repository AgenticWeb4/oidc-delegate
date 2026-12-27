//! 每个错误声明都重新签名，确认即使签名有效，错误的身份或时间仍会被拒绝。
use super::*;
use jsonwebtoken::{Header, encode, jwk::Jwk};
use serde_json::{Value, json};
use std::sync::LazyLock;

const ISSUER: &str = "https://issuer.example.test";
static KEYS: LazyLock<idp::Keys> = LazyLock::new(|| idp::generate().unwrap());
static PUBLIC: LazyLock<DecodingKey> = LazyLock::new(|| {
    let jwk = Jwk::from_encoding_key(&KEYS.access, Algorithm::RS256).unwrap();
    DecodingKey::from_jwk(&jwk).unwrap()
});

fn fixture() -> Value {
    let now = Utc::now().timestamp();
    json!({"iss":ISSUER,"sub":"usr_001","client_id":"oidc-cli","aud":"crm-api","scope":"customers:read","iat":now-300,"exp":now+300,"jti":"unique"})
}
fn sign(claims: Value, alg: Algorithm) -> String {
    let mut header = Header::new(alg);
    header.typ = Some("at+jwt".into());
    encode(&header, &claims, &KEYS.access).unwrap()
}
fn valid(claims: Value) -> bool {
    verify(&sign(claims, Algorithm::RS256), &PUBLIC, ISSUER).is_ok()
}

#[test]
fn trusted_signature_alone_does_not_grant_access() {
    assert!(valid(fixture()));
    for (field, bad) in [
        ("aud", "other-api"),
        ("iss", "https://other.example.test"),
        ("client_id", "unknown"),
        ("sub", ""),
        ("jti", ""),
    ] {
        let mut claims = fixture();
        claims[field] = json!(bad);
        assert!(!valid(claims), "{field}");
    }
}
#[test]
fn expired_or_future_access_token() {
    let now = Utc::now().timestamp();
    for (field, time) in [("exp", now - 1), ("iat", now + 90), ("nbf", now + 90)] {
        let mut claims = fixture();
        claims[field] = json!(time);
        assert!(!valid(claims), "{field}");
    }
}
#[test]
fn required_access_token_claims() {
    for field in fixture().as_object().unwrap().keys() {
        let mut claims = fixture();
        claims.as_object_mut().unwrap().remove(field);
        assert!(!valid(claims), "{field}");
    }
}
#[test]
fn wrong_signature_or_algorithm() {
    let mut token = sign(fixture(), Algorithm::RS256);
    let pos = token.rfind('.').unwrap() + 1;
    let other = if token[pos..].starts_with('A') {
        "B"
    } else {
        "A"
    };
    token.replace_range(pos..pos + 1, other);
    assert!(verify(&token, &PUBLIC, ISSUER).is_err());
    let wrong = sign(fixture(), Algorithm::RS384);
    assert!(verify(&wrong, &PUBLIC, ISSUER).is_err());
}
