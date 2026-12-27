use crate::{Identity, callback, display::Display, verify::verify};
use anyhow::{Context, Result, anyhow, ensure};
use openidconnect::{core::*, *};
use tokio::net::TcpListener;

pub async fn login(
    issuer: &str,
    verbose: bool,
    open_browser: impl FnOnce(url::Url),
) -> Result<Identity> {
    Ok(session(issuer, verbose, &[], open_browser).await?.identity)
}

// 第一阶段 login 只返回身份。CRM 会话还需要 AT，后续请求不再询问密码。
pub struct Session {
    pub http: reqwest::Client,
    pub(crate) verbose: bool,
    pub identity: Identity,
    pub access_token: openidconnect::AccessToken,
}

pub async fn session(
    issuer: &str,
    verbose: bool,
    scopes: &[&str],
    open_browser: impl FnOnce(url::Url),
) -> Result<Session> {
    let out = Display { verbose };
    println!("OIDC Login  ·  {issuer}");
    out.step(1, "发现身份提供商");
    let http = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    let metadata = CoreProviderMetadata::discover_async(IssuerUrl::new(issuer.into())?, &http)
        .await
        .context("无法获取 IdP 配置或公钥，请检查 cargo run -p idp 是否已启动")?;
    out.field("GET", &format!("{issuer}/.well-known/openid-configuration"));
    out.field("issuer", issuer);
    out.field("GET jwks_uri", metadata.jwks_uri().as_str());
    out.field(
        "authorization_endpoint",
        metadata.authorization_endpoint().as_str(),
    );
    let endpoint = metadata
        .token_endpoint()
        .context("缺少 token_endpoint")?
        .clone();
    out.field("token_endpoint", endpoint.as_str());

    out.step(2, "创建登录请求 · Authorization Code + PKCE");
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let redirect_uri = RedirectUrl::new(format!("http://{}/callback", listener.local_addr()?))?;
    let client_id = ClientId::new("oidc-cli".into());
    let client = CoreClient::from_provider_metadata(metadata, client_id, None)
        .set_redirect_uri(redirect_uri);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let flow = CoreAuthenticationFlow::AuthorizationCode;
    let (url, state, nonce) = client
        .authorize_url(flow, CsrfToken::new_random, Nonce::new_random)
        .add_scope(Scope::new("profile".into()))
        .add_scope(Scope::new("email".into()))
        .add_scopes(scopes.iter().map(|s| Scope::new((*s).into())))
        .set_pkce_challenge(challenge)
        .url();
    out.authorization_fields(&url);

    out.step(3, "等待浏览器登录");
    open_browser(url);
    let code = callback::wait(listener, state).await?;

    out.step(4, "已收到授权码，state 校验通过");
    out.field("GET /callback", "code=[已隐藏]");

    out.step(5, "兑换令牌");
    out.field("POST", endpoint.as_str());
    out.field("grant_type", "authorization_code");
    out.field("code_verifier", "[已隐藏]");
    let tokens = client
        .exchange_code(code)?
        .set_pkce_verifier(verifier)
        .request_async(&http)
        .await
        .map_err(|err| match err {
            openidconnect::RequestTokenError::ServerResponse(e) => {
                anyhow!("令牌端点拒绝请求（{}），请重新登录", e.error())
            }
            _ => anyhow!("令牌兑换失败，请检查服务状态和响应格式"),
        })?;
    out.field("access_token", "[已隐藏]");
    out.field("token_type", tokens.token_type().as_ref());
    ensure!(
        tokens.token_type() == &CoreTokenType::Bearer,
        "AT 类型应为 Bearer"
    );

    out.step(6, "验证 ID Token");
    let identity = verify(&tokens, client.id_token_verifier(), &nonce)?;
    out.field("id_token", "[已隐藏]");
    out.field("aud", "oidc-cli");
    println!("       签名、iss、aud、exp、iat、nonce、sub、at_hash 校验通过");
    let ttl = tokens.expires_in().context("缺少 AT 有效期")?;
    out.success(&identity, ttl.as_secs());
    let access_token = tokens.access_token().clone();
    Ok(Session {
        http,
        verbose,
        identity,
        access_token,
    })
}
