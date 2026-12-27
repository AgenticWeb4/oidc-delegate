use anyhow::{Context, Result, ensure};
use chrono::{Duration, Utc};
use openidconnect::TokenResponse;
use openidconnect::{AccessTokenHash, Nonce, OAuth2TokenResponse, core::*};

#[derive(Debug)]
pub struct Identity {
    pub issuer: String,
    pub subject: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub lifetime: i64,
}
pub fn verify(
    tokens: &CoreTokenResponse,
    verifier: CoreIdTokenVerifier<'_>,
    nonce: &Nonce,
) -> Result<Identity> {
    let token = tokens.id_token().context("缺少 ID Token")?;
    let verifier = verifier.set_allowed_algs([CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256]);
    let claims = token
        .claims(&verifier, nonce)
        .context("ID Token 验证失败")?;
    ensure!(
        claims.issue_time() <= Utc::now() + Duration::seconds(30)
            && claims.issue_time() < claims.expiration(),
        "签发时间异常"
    );
    ensure!(!claims.subject().is_empty(), "缺少有效的 sub");
    // 本实验的 IdP 总是签发 at_hash，客户端要求它与收到的 AT 匹配。
    let actual = AccessTokenHash::from_token(
        tokens.access_token(),
        token.signing_alg()?,
        token.signing_key(&verifier)?,
    )?;
    ensure!(
        claims.access_token_hash() == Some(&actual),
        "Access Token 摘要不匹配"
    );
    Ok(Identity {
        issuer: claims.issuer().to_string(),
        subject: claims.subject().to_string(),
        name: claims
            .name()
            .and_then(|names| names.get(None))
            .map(|v| v.as_str().to_owned()),
        email: claims.email().map(|v| v.as_str().to_owned()),
        lifetime: (claims.expiration() - claims.issue_time()).num_seconds(),
    })
}

#[cfg(test)]
mod tests;
