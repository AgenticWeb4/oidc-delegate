use crate::state::{App, Grant, random};
use chrono::Utc;
use jsonwebtoken::{Algorithm, Header, encode};
use openidconnect::AccessToken;
use serde_json::json;

pub const LIFETIME: i64 = 900;

pub fn issue(app: &App, grant: &Grant) -> anyhow::Result<AccessToken> {
    // 第一阶段的随机 AT 无法在 CRM 本地验签。这里把用户、受众和已授予的范围一起签名。
    let mut header = Header::new(Algorithm::RS256);
    header.typ = Some("at+jwt".into());
    header.kid = Some(app.key.kid.clone());
    let now = Utc::now().timestamp();
    // 只把已授予的 CRM 操作交给资源服务器。
    let scope = grant
        .request
        .scope
        .split(' ')
        .filter(|s| s.starts_with("customers:"))
        .collect::<Vec<_>>()
        .join(" ");
    let claims = json!({
        "iss":app.issuer,"sub":grant.user.sub,"aud":"crm-api",
        "client_id":grant.request.client_id,"scope":scope,
        "iat":now,"exp":now+LIFETIME,"jti":random()
    });
    Ok(AccessToken::new(encode(&header, &claims, &app.key.access)?))
}
