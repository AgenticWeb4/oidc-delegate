use crate::{
    authorize::Request,
    error::Error,
    state::{App, Grant, Pending, random},
    users,
};
use askama::Template;
use axum::{
    Form,
    extract::State,
    http::HeaderMap,
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage {
    transaction: String,
    username: String,
    failed: bool,
    style: &'static str,
}

pub fn page(app: &App, request: Request, username: Option<String>) -> Response {
    let cookie = random();
    let transaction = app.logins.insert(Pending {
        request,
        cookie: cookie.clone(),
    });
    let header =
        format!("oidc_{transaction}={cookie}; HttpOnly; SameSite=Lax; Path=/login; Max-Age=300");
    let page = LoginPage {
        transaction,
        failed: username.is_some(),
        username: username.unwrap_or_default(),
        style: include_str!("../static/style.css"),
    };
    ([("set-cookie", header)], Html(page.render().unwrap())).into_response()
}

#[derive(Deserialize)]
pub struct LoginForm {
    transaction: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    action: String,
}

pub async fn login(
    State(app): State<App>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Result<Response, Error> {
    let cookies = headers
        .get("cookie")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    // 表单和发起登录的浏览器必须匹配，授权参数始终来自服务端。
    let Some(pending) = app.logins.take_if(&form.transaction, |p| {
        let expected = format!("oidc_{}={}", form.transaction, p.cookie);
        cookies.split(';').any(|pair| pair.trim() == expected)
    }) else {
        return Ok((
            axum::http::StatusCode::BAD_REQUEST,
            Html("登录请求已失效或与浏览器不匹配，请从终端重新登录。"),
        )
            .into_response());
    };
    let request = pending.request;
    if form.action == "cancel" {
        return Ok(request.redirect("error", "access_denied"));
    }
    let username = form.username.clone();
    let user =
        tokio::task::spawn_blocking(move || users::authenticate(&form.username, &form.password))
            .await
            .map_err(|_| Error::Server)?;
    let Some(user) = user else {
        return Ok(page(&app, request, Some(username)));
    };
    let code = app.codes.insert(Grant {
        request: request.clone(),
        user,
    });
    tracing::info!("用户已通过验密，签发一次性授权码");
    Ok(request.redirect("code", &code))
}
