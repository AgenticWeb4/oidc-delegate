mod access_token;
mod authorize;
mod discovery;
mod error;
mod login;
mod scopes;
mod signing;
mod state;
mod token;
mod users;

use axum::{
    Router,
    extract::Request,
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use state::Provider;
use std::{net::SocketAddr, sync::Arc};

pub fn app(address: SocketAddr) -> anyhow::Result<Router> {
    anyhow::ensure!(address.ip().is_loopback(), "仅支持本机回环地址");
    let state = Arc::new(Provider {
        issuer: format!("http://{address}"),
        key: signing::generate()?,
        logins: state::store(state::LOGIN_TTL_SECONDS),
        codes: state::store(state::CODE_TTL_SECONDS),
    });
    Ok(Router::new()
        .route("/", get(index))
        .route(
            "/.well-known/openid-configuration",
            get(discovery::configuration),
        )
        .route("/jwks", get(discovery::jwks))
        .route("/authorize", get(authorize::authorize))
        .route("/login", post(login::login))
        .route("/token", post(token::token))
        .layer(middleware::from_fn(move |req, next| {
            local_only(address, req, next)
        }))
        .with_state(state))
}

async fn index() -> &'static str {
    "本地身份提供商正在运行。请在终端运行 cargo run -p cli -- login"
}

async fn local_only(address: SocketAddr, req: Request, next: Next) -> Response {
    if req.headers().get("host").and_then(|h| h.to_str().ok()) != Some(&address.to_string()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut response = next.run(req).await;
    for (name, value) in [
        ("cache-control", "no-store"),
        ("pragma", "no-cache"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'",
        ),
    ] {
        response.headers_mut().insert(name, value.parse().unwrap());
    }
    response
}

// 测试只能生成全新的密钥，无法读取运行中服务的密钥。
#[cfg(feature = "test-fixtures")]
pub use signing::{Keys, generate};
