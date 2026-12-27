use crate::{
    App,
    error::{TokenError, forbidden},
};
use anyhow::{Context, ensure};
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, request::Parts},
    response::Response,
};
use chrono::Utc;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Principal {
    pub sub: String,
    client_id: String,
    scope: String,
    jti: String,
    iat: i64,
    exp: i64,
}

fn verify(token: &str, key: &DecodingKey, issuer: &str) -> anyhow::Result<Principal> {
    let mut rules = Validation::new(Algorithm::RS256);
    rules.set_issuer(&[issuer]);
    rules.set_audience(&["crm-api"]);
    rules.set_required_spec_claims(&["iss", "aud", "sub", "exp"]);
    rules.leeway = 0;
    rules.validate_nbf = true;
    let claims = decode::<Principal>(token, key, &rules)?.claims;
    let now = Utc::now().timestamp();
    ensure!(
        claims.iat <= now + 30 && claims.iat < claims.exp,
        "签发时间不合法"
    );
    ensure!(claims.exp > now, "令牌过期");
    ensure!(
        !claims.sub.is_empty() && !claims.jti.is_empty(),
        "缺少主体或令牌标识"
    );
    ensure!(claims.client_id == "oidc-cli", "客户端不符");
    Ok(claims)
}

async fn authenticate(app: &App, token: &str) -> anyhow::Result<Principal> {
    // 同一把公钥也能验证 IDT，所以还要限定 AT 类型和 crm-api 受众。
    let header = decode_header(token)?;
    ensure!(header.alg == Algorithm::RS256, "算法不符");
    ensure!(header.typ.as_deref() == Some("at+jwt"), "类型不符");
    let kid = header.kid.context("缺少 kid")?;
    let key = app.keys.lock().await.find(&kid).await?;
    verify(token, &key, &app.issuer)
}

fn bearer_token(headers: &HeaderMap) -> Result<&str, TokenError> {
    let mut values = headers.get_all("authorization").iter();
    let header = values.next().ok_or(TokenError::Missing)?;
    let value = header.to_str().map_err(|_| TokenError::Invalid)?;
    let (scheme, token) = value.split_once(' ').ok_or(TokenError::Invalid)?;
    if values.next().is_some() || !scheme.eq_ignore_ascii_case("Bearer") {
        return Err(TokenError::Invalid);
    }
    Ok(token.trim_start())
}

impl FromRequestParts<App> for Principal {
    type Rejection = TokenError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, TokenError> {
        let token = bearer_token(&parts.headers)?;
        let Ok(user) = authenticate(app, token).await else {
            app.log("认证失败 · 拒绝 Access Token");
            return Err(TokenError::Invalid);
        };
        if app.verbose {
            println!(
                "{} {} · AT 类型、签名、签发方、受众和时间通过 · {} · {}",
                parts.method,
                parts.uri.path(),
                user.sub,
                user.scope
            );
        }
        Ok(user)
    }
}

impl Principal {
    pub fn require(&self, app: &App, scope: &str) -> Result<(), Response> {
        if !self.scope.split(' ').any(|s| s == scope) {
            app.log(&format!("  {scope} · 权限不足"));
            return Err(forbidden(scope));
        }
        app.log(&format!("  {scope} · 允许"));
        Ok(())
    }
}

#[cfg(test)]
mod tests;
