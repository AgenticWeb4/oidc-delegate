//! 两个真实 HTTP 服务，仅用 reqwest 代替浏览器填写表单。
use openidconnect::PkceCodeChallenge;
use reqwest::{Client, Response, Url, redirect::Policy};
use serde_json::Value;
use std::time::Duration;
use tokio::net::TcpListener;

struct Lab {
    issuer: String,
    http: Client,
}

fn param(url: &Url, key: &str) -> String {
    url.query_pairs()
        .find(|(k, _)| k == key)
        .unwrap()
        .1
        .into_owned()
}
fn location(response: Response) -> Url {
    assert_eq!(response.status(), 303);
    response.headers()["location"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap()
}
impl Lab {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = idp::app(addr).unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            issuer: format!("http://{addr}"),
            http: Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .build()
                .unwrap(),
        }
    }

    async fn submit(&self, url: Url, name: &str, password: &str, action: &str) -> Response {
        let page = self.http.get(url).send().await.unwrap();
        let cookie = page.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let html = page.text().await.unwrap();
        let transaction = html
            .split_once("name=\"transaction\" value=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        let form = [
            ("transaction", transaction),
            ("username", name),
            ("password", password),
            ("action", action),
        ];
        let post = || self.http.post(format!("{}/login", self.issuer)).form(&form);
        assert_eq!(post().send().await.unwrap().status(), 400);
        post().header("cookie", cookie).send().await.unwrap()
    }

    async fn run_cli(&self, name: &str, action: &str) -> anyhow::Result<cli::Identity> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let login = cli::login(&self.issuer, true, |url| tx.send(url).unwrap());
        let browser = async {
            let url = rx.await.unwrap();
            let mut wrong: Url = param(&url, "redirect_uri").parse().unwrap();
            wrong.set_query(Some("code=unused&state=wrong"));
            assert_eq!(self.http.get(wrong).send().await.unwrap().status(), 400);
            let callback = location(self.submit(url, name, &format!("{name}123"), action).await);
            assert!(
                callback
                    .query_pairs()
                    .all(|(k, _)| matches!(k.as_ref(), "code" | "state" | "error"))
            );
            assert_eq!(self.http.get(callback).send().await.unwrap().status(), 200);
        };
        tokio::time::timeout(Duration::from_secs(15), async {
            tokio::join!(login, browser).0
        })
        .await
        .unwrap()
    }

    fn authorization(&self, challenge: &str) -> Url {
        let mut url: Url = format!("{}/authorize", self.issuer).parse().unwrap();
        url.query_pairs_mut().extend_pairs([
            ("client_id", "oidc-cli"),
            ("response_type", "code"),
            ("scope", "openid"),
            ("state", "test"),
            ("nonce", "nonce"),
            ("redirect_uri", REDIRECT),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge),
        ]);
        url
    }
}
const REDIRECT: &str = "http://127.0.0.1:34567/callback";

#[tokio::test]
async fn alice_and_bob_login() {
    let lab = Lab::start().await;
    for (name, id) in [
        ("alice", "usr_001"),
        ("bob", "usr_002"),
        ("alice", "usr_001"),
    ] {
        let identity = lab.run_cli(name, "login").await.unwrap();
        assert_eq!(identity.subject, id);
        assert_eq!(identity.issuer, lab.issuer);
        assert_eq!(identity.name.unwrap().to_lowercase(), name);
        assert_eq!(identity.email.unwrap(), format!("{name}@example.test"));
    }
}

#[tokio::test]
async fn cancel_login() {
    let lab = Lab::start().await;
    assert!(
        lab.run_cli("alice", "cancel")
            .await
            .unwrap_err()
            .to_string()
            .contains("access_denied")
    );
}

#[tokio::test]
async fn wrong_password_and_unknown_user() {
    let lab = Lab::start().await;
    let (challenge, _) = PkceCodeChallenge::new_random_sha256();
    for name in ["alice", "unknown"] {
        let response = lab
            .submit(
                lab.authorization(challenge.as_str()),
                name,
                "incorrect",
                "login",
            )
            .await;
        assert_eq!(response.status(), 200);
        assert!(response.text().await.unwrap().contains("用户名或密码错误"));
    }
}

#[tokio::test]
async fn public_keys_only() {
    let lab = Lab::start().await;
    let get = |path: &str| lab.http.get(format!("{}{path}", lab.issuer)).send();
    let config: Value = get("/.well-known/openid-configuration")
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(config["issuer"], lab.issuer);
    assert!(config.get("userinfo_endpoint").is_none());
    let jwks: Value = get("/jwks").await.unwrap().json().await.unwrap();
    let key = &jwks["keys"][0];
    assert_eq!(key["kty"], "RSA");
    assert!(key["n"].is_string() && key["kid"].is_string());
    for field in ["d", "p", "q", "dp", "dq", "qi"] {
        assert!(key.get(field).is_none())
    }
}

#[tokio::test]
async fn invalid_authorization_requests() {
    let lab = Lab::start().await;
    let (challenge, _) = PkceCodeChallenge::new_random_sha256();
    let original = lab.authorization(challenge.as_str());
    for (field, replacement, error) in [
        ("client_id", "unknown", ""),
        ("redirect_uri", "http://example.test/callback", ""),
        ("redirect_uri", "http://127.0.0.1:8888/callback?next=x", ""),
        ("scope", "email", "invalid_scope"),
        ("scope", "openid offline_access", "invalid_scope"),
        ("code_challenge_method", "plain", "invalid_request"),
        ("code_challenge", "", "invalid_request"),
        ("nonce", "", "invalid_request"),
        ("response_type", "token", "unsupported_response_type"),
    ] {
        let mut url = original.clone();
        url.set_query(None);
        for (key, value) in original.query_pairs() {
            if key == field && replacement.is_empty() {
                continue;
            }
            url.query_pairs_mut()
                .append_pair(&key, if key == field { replacement } else { &value });
        }
        let response = lab.http.get(url).send().await.unwrap();
        if error.is_empty() {
            assert_eq!(response.status(), 400);
            assert!(!response.headers().contains_key("location"));
        } else {
            assert_eq!(param(&location(response), "error"), error);
        }
    }
}

#[tokio::test]
async fn pkce_binding_and_concurrent_exchange() {
    let lab = Lab::start().await;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let callback = location(
        lab.submit(
            lab.authorization(challenge.as_str()),
            "alice",
            "alice123",
            "login",
        )
        .await,
    );
    let code = param(&callback, "code");
    let exchange = |client: &str, uri: &str, secret: &str| {
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("client_id", client),
            ("redirect_uri", uri),
        ];
        if !secret.is_empty() {
            form.push(("code_verifier", secret))
        }
        lab.http
            .post(format!("{}/token", lab.issuer))
            .form(&form)
            .send()
    };
    let secret = verifier.secret().as_str();
    for (client, uri, proof) in [
        ("oidc-cli", REDIRECT, ""),
        ("oidc-cli", REDIRECT, challenge.as_str()),
        ("other", REDIRECT, secret),
        ("oidc-cli", "http://127.0.0.1:34568/callback", secret),
    ] {
        let response = exchange(client, uri, proof).await.unwrap();
        assert_eq!(response.status(), 400);
        let body: Value = response.json().await.unwrap();
        assert_eq!(
            body["error"],
            if proof.is_empty() {
                "invalid_request"
            } else {
                "invalid_grant"
            }
        );
    }
    let redeem = || exchange("oidc-cli", REDIRECT, secret);
    let (a, b) = tokio::join!(redeem(), redeem());
    let mut responses = [a.unwrap(), b.unwrap()];
    responses.sort_by_key(Response::status);
    let [success, replay] = responses;
    assert_eq!(success.status(), 200);
    assert_eq!(success.headers()["cache-control"], "no-store");
    let data: Value = success.json().await.unwrap();
    assert!(data["access_token"].is_string() && data["id_token"].is_string());
    assert!(data.get("refresh_token").is_none());
    assert_eq!(replay.status(), 400);
    assert_eq!(redeem().await.unwrap().status(), 400);
}
