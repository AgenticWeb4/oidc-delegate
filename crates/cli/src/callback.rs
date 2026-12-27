use anyhow::{Context, Result, anyhow};
use axum::{
    Router,
    extract::Query,
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::get,
};
use openidconnect::{AuthorizationCode, CsrfToken};
use serde::Deserialize;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{net::TcpListener, sync::oneshot};

#[derive(Deserialize)]
struct Callback {
    state: String,
    code: Option<String>,
    error: Option<String>,
}

pub async fn wait(listener: TcpListener, state: CsrfToken) -> Result<AuthorizationCode> {
    let (tx, rx) = oneshot::channel();
    let sender = Arc::new(Mutex::new(Some(tx)));
    let route = get(move |Query(query): Query<Callback>| {
        let sender = sender.clone();
        let matches = bool::from(query.state.as_bytes().ct_eq(state.secret().as_bytes()));
        async move {
            // 忽略不属于本次登录的回调，继续等正确的浏览器请求。
            if !matches {
                return (
                    StatusCode::BAD_REQUEST,
                    Html("state 不匹配，请返回原登录页。"),
                )
                    .into_response();
            }
            let result = match (query.code, query.error) {
                (Some(code), None) if !code.is_empty() => Ok(AuthorizationCode::new(code)),
                (None, Some(error)) if error == "access_denied" => {
                    Err(anyhow!("用户已取消登录（access_denied）"))
                }
                _ => Err(anyhow!("授权失败，请重新登录")),
            };
            if let Some(tx) = sender.lock().unwrap().take() {
                let _ = tx.send(result);
            }
            (
                [
                    ("cache-control", "no-store"),
                    ("referrer-policy", "no-referrer"),
                ],
                Html(include_str!("../templates/callback.html")),
            )
                .into_response()
        }
    });
    let (stop, shutdown) = oneshot::channel();
    let server = tokio::spawn(async move {
        axum::serve(listener, Router::new().route("/callback", route))
            .with_graceful_shutdown(async {
                let _ = shutdown.await;
            })
            .await
    });
    let result = tokio::time::timeout(Duration::from_secs(300), rx).await;
    let _ = stop.send(());
    // 给浏览器留出接收 HTML 的时间，闲置连接不能阻塞兑换。
    let _ = tokio::time::timeout(Duration::from_secs(1), server).await;
    result.context("等待浏览器超时，请重新登录")??
}
