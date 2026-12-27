use crate::{
    authorize::Request,
    error::{Error, server},
    state::{App, Grant, LOGIN_TTL_SECONDS, Pending, random, take_if},
    users,
};
use askama::Template;
use axum::{
    Form,
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use axum_extra::extract::CookieJar;
use serde::Deserialize;

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage {
    transaction: String,
    username: Option<String>,
    permissions: Vec<&'static str>,
}

pub fn page(app: &App, request: Request, username: Option<String>) -> Response {
    let permissions = crate::scopes::permissions(&request.scope);
    let transaction = random();
    let cookie = random();
    let header = format!(
        "oidc_{transaction}={cookie}; HttpOnly; SameSite=Lax; Path=/login; Max-Age={LOGIN_TTL_SECONDS}"
    );
    app.logins
        .insert(transaction.clone(), Pending { request, cookie });
    let page = LoginPage {
        transaction,
        username,
        permissions,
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
    cookies: CookieJar,
    Form(form): Form<LoginForm>,
) -> Result<Response, Error> {
    let id = &form.transaction;
    let cookie = cookies.get(&format!("oidc_{id}")).map(|c| c.value());
    let Some(pending) = take_if(&app.logins, id, |p| Some(p.cookie.as_str()) == cookie) else {
        let msg = Html("登录请求已失效或与浏览器不匹配，请从终端重新登录。");
        return Ok((StatusCode::BAD_REQUEST, msg).into_response());
    };
    let request = pending.request;
    if form.action == "cancel" {
        return Ok(request.redirect("error", "access_denied"));
    }
    let username = form.username.clone();
    let user =
        tokio::task::spawn_blocking(move || users::authenticate(&form.username, &form.password))
            .await
            .map_err(server)?;
    let Some(user) = user else {
        return Ok(page(&app, request, Some(username)));
    };
    // 第一阶段验密后就能发码。现在还要核对业务授权，例如 Bob 密码正确也不能申请写权限。
    if !crate::scopes::allowed_for(user.sub, &request.scope) {
        return Ok(request.redirect("error", "access_denied"));
    }
    let code = random();
    let redirect = request.redirect("code", &code);
    app.codes.insert(code, Grant { request, user });
    tracing::info!("用户已通过验密，签发一次性授权码");
    Ok(redirect)
}
