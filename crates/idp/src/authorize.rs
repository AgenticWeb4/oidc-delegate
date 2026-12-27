use crate::{
    login,
    state::{App, CLIENT},
};
use axum::{
    extract::{Query, State},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use url::Url;

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Request {
    pub client_id: String,
    pub redirect_uri: String,
    pub response_type: String,
    pub scope: String,
    pub state: String,
    pub nonce: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
}

fn registered(uri: &str) -> bool {
    // 只允许端口变化。整串比较还可拒绝用户信息、查询串和路径别名。
    let Ok(url) = Url::parse(uri) else {
        return false;
    };
    url.port_or_known_default()
        .is_some_and(|port| port != 0 && uri == format!("http://127.0.0.1:{port}/callback"))
}
impl Request {
    pub fn redirect(&self, key: &str, value: &str) -> Response {
        let mut url = Url::parse(&self.redirect_uri).unwrap();
        url.query_pairs_mut()
            .append_pair(key, value)
            .append_pair("state", &self.state);
        Redirect::to(url.as_str()).into_response()
    }
}
pub async fn authorize(State(app): State<App>, Query(req): Query<Request>) -> Response {
    if req.client_id != CLIENT || !registered(&req.redirect_uri) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Html(include_str!("../templates/error.html")),
        )
            .into_response();
    }
    if req.response_type.is_empty() {
        return req.redirect("error", "invalid_request");
    }
    if req.response_type != "code" {
        return req.redirect("error", "unsupported_response_type");
    }
    let scopes: Vec<_> = req.scope.split(' ').collect();
    if !scopes.contains(&"openid")
        || scopes
            .iter()
            .any(|s| !matches!(*s, "openid" | "profile" | "email"))
    {
        return req.redirect("error", "invalid_scope");
    }
    if req.state.is_empty()
        || req.nonce.is_empty()
        || req.code_challenge_method != "S256"
        || req.code_challenge.len() != 43
        || !req
            .code_challenge
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return req.redirect("error", "invalid_request");
    }
    login::page(&app, req, None)
}
