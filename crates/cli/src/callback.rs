use anyhow::{Context, Result, anyhow};
use axum::{Router, extract::Query, http::StatusCode, response::*, routing::get};
use openidconnect::{AuthorizationCode, CsrfToken};
use serde::Deserialize;
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::{net::TcpListener, sync::mpsc, time::timeout};

#[derive(Deserialize)]
struct Callback {
    state: String,
    code: Option<String>,
    error: Option<String>,
}

pub async fn wait(listener: TcpListener, state: CsrfToken) -> Result<AuthorizationCode> {
    let (sender, mut rx) = mpsc::channel(1);
    let shutdown = sender.clone();
    let route = get(move |Query(query): Query<Callback>| {
        let sender = sender.clone();
        let matches = bool::from(query.state.as_bytes().ct_eq(state.secret().as_bytes()));
        async move {
            // 忽略不属于本次登录的回调，继续等正确的浏览器请求。
            if !matches {
                let msg = Html("state 不匹配，请返回原登录页。");
                return (StatusCode::BAD_REQUEST, msg).into_response();
            }
            let result = match (query.code, query.error) {
                (Some(code), None) if !code.is_empty() => Ok(AuthorizationCode::new(code)),
                (None, Some(error)) if error == "access_denied" => {
                    Err(anyhow!("用户取消或账号无权申请该权限（access_denied）"))
                }
                _ => Err(anyhow!("授权失败，请重新登录")),
            };
            let _ = sender.try_send(result);
            let headers = [
                ("cache-control", "no-store"),
                ("referrer-policy", "no-referrer"),
            ];
            let page = Html(include_str!("../templates/callback.html"));
            (headers, page).into_response()
        }
    });
    let app = Router::new().route("/callback", route);
    let server =
        axum::serve(listener, app).with_graceful_shutdown(async move { shutdown.closed().await });
    let task = tokio::spawn(server.into_future());
    let result = timeout(Duration::from_secs(300), rx.recv()).await;
    drop(rx); // 关闭回调通道，通知服务停止接收新连接。
    let _ = timeout(Duration::from_secs(1), task).await;
    let response = result.context("等待浏览器超时，请重新登录")?;
    response.context("回调服务已关闭")?
}
