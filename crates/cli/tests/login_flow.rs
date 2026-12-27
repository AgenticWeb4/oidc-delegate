//! 真实 HTTP 端点。reqwest 代替浏览器，手动检查 Cookie 和重定向。
use anyhow::{Context, Result};
use openidconnect::PkceCodeChallenge;
use reqwest::{Client, Response, Url, redirect::Policy};
use serde_json::{Value, json};
use std::time::Duration;
use test_case::test_case;
use tokio::{net::TcpListener, task::JoinHandle};

const REDIRECT: &str = "http://127.0.0.1:34567/callback";
const READ: &[&str] = &["customers:read"];
const BOTH: &[&str] = &["customers:read", "customers:write"];

struct Lab {
    idp: JoinHandle<()>,
    issuer: String,
    http: Client,
}
fn param(url: &Url, key: &str) -> String {
    let (_, v) = url.query_pairs().find(|(k, _)| k == key).unwrap();
    v.into_owned()
}
fn location(response: Response) -> Result<Url> {
    assert_eq!(response.status(), 303);
    Ok(response.headers()["location"].to_str()?.parse()?)
}
impl Lab {
    async fn start() -> Result<Self> {
        Self::bind("127.0.0.1:0").await
    }
    async fn bind(address: &str) -> Result<Self> {
        let socket = TcpListener::bind(address).await?;
        let addr = socket.local_addr()?;
        let router = idp::app(addr)?;
        let idp = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
        let local = Client::builder().no_proxy();
        let http = local.redirect(Policy::none()).build()?;
        let issuer = format!("http://{addr}");
        Ok(Self { idp, http, issuer })
    }
    async fn crm(&self) -> Result<String> {
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let api = format!("http://{}/api/customers", socket.local_addr()?);
        let router = crm::app(&self.issuer, true).await?;
        tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
        Ok(api)
    }
    async fn submit(&self, url: Url, name: &str, password: &str, action: &str) -> Result<Response> {
        let page = self.http.get(url).send().await?;
        let header = page.headers()["set-cookie"].to_str()?;
        let cookie = header.split_once(';').context("Cookie 属性")?.0.to_owned();
        let html = page.text().await?;
        let marker = "name=\"transaction\" value=\"";
        let (_, value) = html.split_once(marker).context("登录表单")?;
        let transaction = value.split('"').next().unwrap();
        let form =
            json!({"transaction":transaction,"username":name,"password":password,"action":action});
        let post = || self.http.post(format!("{}/login", self.issuer)).form(&form);
        assert_eq!(post().send().await?.status(), 400);
        Ok(post().header("cookie", cookie).send().await?)
    }
    async fn login(&self, name: &str, scopes: &[&str]) -> Result<cli::Session> {
        self.authorize(name, scopes, "login").await
    }
    async fn authorize(&self, name: &str, scopes: &[&str], action: &str) -> Result<cli::Session> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let login = cli::session(&self.issuer, true, scopes, |url| tx.send(url).unwrap());
        let browser = async {
            let url = rx.await?;
            let mut wrong: Url = param(&url, "redirect_uri").parse()?;
            wrong.set_query(Some("code=unused&state=wrong"));
            assert_eq!(self.http.get(wrong).send().await?.status(), 400);
            let password = format!("{name}123");
            let page = self.submit(url, name, &password, action).await?;
            let callback = location(page)?;
            for (key, _) in callback.query_pairs() {
                assert!(matches!(key.as_ref(), "code" | "state" | "error"));
            }
            assert_eq!(self.http.get(callback).send().await?.status(), 200);
            Ok::<_, anyhow::Error>(())
        };
        let flow = async { tokio::try_join!(login, browser) };
        let (session, ()) = tokio::time::timeout(Duration::from_secs(15), flow).await??;
        Ok(session)
    }
    fn request(&self, challenge: &str) -> Value {
        json!({"client_id":"oidc-cli","response_type":"code","scope":"openid",
            "state":"test","nonce":"nonce","redirect_uri":REDIRECT,
            "code_challenge_method":"S256","code_challenge":challenge})
    }
    fn url(&self, params: &Value) -> Result<Url> {
        let endpoint = format!("{}/authorize", self.issuer);
        Ok(self.http.get(endpoint).query(params).build()?.url().clone())
    }
}

#[tokio::test]
async fn alice_and_bob_login() -> Result<()> {
    let lab = Lab::start().await?;
    let cases = [
        ("alice", "usr_001"),
        ("bob", "usr_002"),
        ("alice", "usr_001"),
    ];
    for (name, id) in cases {
        let user = lab.login(name, &[]).await?.identity;
        assert_eq!(user.subject, id);
        assert_eq!(user.issuer, lab.issuer);
        assert_eq!(user.name.unwrap().to_lowercase(), name);
        assert_eq!(user.email.unwrap(), format!("{name}@example.test"));
    }
    Ok(())
}
#[test_case("alice",&[],"cancel";"cancel_login")]
#[test_case("bob",BOTH,"login";"bob_cannot_obtain_write_permission")]
#[tokio::test]
async fn denied(user: &str, scopes: &[&str], action: &str) -> Result<()> {
    let lab = Lab::start().await?;
    let result = lab.authorize(user, scopes, action).await;
    assert!(result.err().unwrap().to_string().contains("access_denied"));
    Ok(())
}
#[tokio::test]
async fn wrong_password_and_unknown_user() -> Result<()> {
    let lab = Lab::start().await?;
    let (challenge, _) = PkceCodeChallenge::new_random_sha256();
    let url = lab.url(&lab.request(challenge.as_str()))?;
    for name in ["alice", "unknown"] {
        let page = lab.submit(url.clone(), name, "incorrect", "login").await?;
        assert_eq!(page.status(), 200);
        assert!(page.text().await?.contains("用户名或密码错误"));
    }
    Ok(())
}
#[tokio::test]
async fn public_keys_only() -> Result<()> {
    let lab = Lab::start().await?;
    let get = |path: &str| lab.http.get(format!("{}{path}", lab.issuer)).send();
    let config: Value = get("/.well-known/openid-configuration")
        .await?
        .json()
        .await?;
    assert_eq!(config["issuer"], lab.issuer);
    assert!(config.get("userinfo_endpoint").is_none());
    let jwks: Value = get("/jwks").await?.json().await?;
    let key = &jwks["keys"][0];
    assert_eq!(key["kty"], "RSA");
    assert!(key["n"].is_string() && key["kid"].is_string());
    for field in ["d", "p", "q", "dp", "dq", "qi"] {
        assert!(key.get(field).is_none())
    }
    Ok(())
}
#[tokio::test]
async fn invalid_authorization_requests() -> Result<()> {
    let lab = Lab::start().await?;
    let (challenge, _) = PkceCodeChallenge::new_random_sha256();
    for (field, replacement, error) in [
        ("client_id", "unknown", ""),
        ("redirect_uri", "http://example.test/callback", ""),
        ("redirect_uri", "http://127.0.0.1:8888/callback?next=x", ""),
        ("scope", "openid  email", "invalid_scope"),
        ("scope", "email", "invalid_scope"),
        ("scope", "openid offline_access", "invalid_scope"),
        ("code_challenge_method", "plain", "invalid_request"),
        ("code_challenge", "", "invalid_request"),
        ("state", "", "invalid_request"),
        ("response_type", "", "invalid_request"),
        ("nonce", "", "invalid_request"),
        ("response_type", "token", "unsupported_response_type"),
    ] {
        let mut params = lab.request(challenge.as_str());
        if replacement.is_empty() {
            params.as_object_mut().unwrap().remove(field);
        } else {
            params[field] = replacement.into();
        }
        let response = lab.http.get(lab.url(&params)?).send().await?;
        if error.is_empty() {
            assert_eq!(response.status(), 400);
            assert!(!response.headers().contains_key("location"));
        } else {
            assert_eq!(param(&location(response)?, "error"), error);
        }
    }
    Ok(())
}
#[tokio::test]
async fn pkce_binding_and_concurrent_exchange() -> Result<()> {
    let lab = Lab::start().await?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let url = lab.url(&lab.request(challenge.as_str()))?;
    let page = lab.submit(url, "alice", "alice123", "login").await?;
    let code = param(&location(page)?, "code");
    let endpoint = format!("{}/token", lab.issuer);
    let exchange = |client: &str, uri: &str, proof: &str| {
        let mut form = json!({"grant_type":"authorization_code","code":code,"client_id":client,"redirect_uri":uri});
        if !proof.is_empty() {
            form["code_verifier"] = proof.into();
        }
        lab.http.post(&endpoint).form(&form).send()
    };
    let secret = verifier.secret().as_str();
    for (client, uri, proof) in [
        ("oidc-cli", REDIRECT, ""),
        ("oidc-cli", REDIRECT, challenge.as_str()),
        ("other", REDIRECT, secret),
        ("oidc-cli", "http://127.0.0.1:34568/callback", secret),
    ] {
        let r = exchange(client, uri, proof).await?;
        assert_eq!(r.status(), 400);
        let body: Value = r.json().await?;
        let error = match proof {
            "" => "invalid_request",
            _ => "invalid_grant",
        };
        assert_eq!(body["error"], error);
    }
    let redeem = || exchange("oidc-cli", REDIRECT, secret);
    let (a, b) = tokio::try_join!(redeem(), redeem())?;
    let (ok, replay) = if a.status() == 200 { (a, b) } else { (b, a) };
    assert_eq!(ok.status(), 200);
    assert_eq!(replay.status(), 400);
    assert_eq!(redeem().await?.status(), 400);
    assert_eq!(ok.headers()["cache-control"], "no-store");
    let data: Value = ok.json().await?;
    assert!(data.get("refresh_token").is_none());
    let api = lab.crm().await?;
    // 同一把密钥签发的 IDT 和无业务权限的 AT 应分别得到 401、403。
    for (field, status) in [("id_token", 401), ("access_token", 403)] {
        let token = data[field].as_str().unwrap();
        let response = lab.http.get(&api).bearer_auth(token).send().await?;
        assert_eq!(response.status(), status);
    }
    Ok(())
}

fn get(api: &str, user: &cli::Session) -> reqwest::RequestBuilder {
    user.http.get(api).bearer_auth(user.access_token.secret())
}
#[tokio::test]
async fn crm_owner_isolation_and_offline_verification() -> Result<()> {
    let lab = Lab::start().await?;
    let api = lab.crm().await?;
    let alice = lab.login("alice", READ).await?;
    let bob = lab.login("bob", READ).await?;
    lab.idp.abort();
    let _ = lab.idp.await;
    let cases = [
        (alice, ["C001", "C002"], "C003"),
        (bob, ["C003", "C004"], "C001"),
    ];
    for (user, ids, foreign) in cases {
        let rows: Vec<Value> = get(&api, &user).send().await?.json().await?;
        let actual: Vec<_> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(actual, ids);
        for id in [foreign, "C999"] {
            let r = get(&format!("{api}/{id}"), &user).send().await?;
            assert_eq!(r.status(), 404);
        }
    }
    Ok(())
}

#[tokio::test]
async fn crm_write_scope_and_ownership() -> Result<()> {
    let lab = Lab::start().await?;
    let api = lab.crm().await?;
    let read = lab.login("alice", READ).await?;
    let write = lab.login("alice", BOTH).await?;
    let patch = |user: &cli::Session, id: &str, data: Value| {
        let req = lab.http.patch(format!("{api}/{id}"));
        req.bearer_auth(user.access_token.secret())
            .json(&data)
            .send()
    };
    let contact = json!({"contact":"张伟"});
    let denied = patch(&read, "C001", contact.clone()).await?;
    assert_eq!(denied.status(), 403);
    let challenge = denied.headers()["www-authenticate"].to_str()?;
    assert!(challenge.contains("customers:write"));
    assert_eq!(patch(&write, "C003", contact.clone()).await?.status(), 404);
    let extra = json!({"contact":"李","owner_id":"usr_002"});
    assert_eq!(patch(&write, "C001", extra).await?.status(), 422);
    assert_eq!(patch(&write, "C001", contact).await?.status(), 200);
    let row: Value = get(&format!("{api}/C001"), &read)
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(row["contact"], "张伟");
    assert_eq!(row["owner_id"], "usr_001");
    Ok(())
}
#[tokio::test]
async fn crm_requires_bearer() -> Result<()> {
    let lab = Lab::start().await?;
    let api = lab.crm().await?;
    let missing = lab.http.get(&api).send().await?;
    assert_eq!(missing.status(), 401);
    assert_eq!(
        missing.headers()["www-authenticate"],
        r#"Bearer realm="crm""#
    );
    assert_eq!(missing.json::<Value>().await?["error"], "missing_token");

    let user = lab.login("alice", READ).await?;
    let token = user.access_token.secret();
    let request = |value: String| lab.http.get(&api).header("authorization", value);
    let valid = request(format!("bEaReR   {token}")).send().await?;
    assert_eq!(valid.status(), 200);

    for invalid in [
        request("Bearer not-a-jwt".into()),
        request(format!("Basic {token}")),
        request(format!("Bearer {token}")).header("authorization", "Bearer duplicate"),
    ] {
        let response = invalid.send().await?;
        assert_eq!(response.status(), 401);
        assert_eq!(
            response.headers()["www-authenticate"],
            r#"Bearer error="invalid_token""#
        );
        assert_eq!(response.json::<Value>().await?["error"], "invalid_token");
    }
    Ok(())
}
#[tokio::test]
async fn crm_refreshes_unknown_key_after_rotation() -> Result<()> {
    let lab = Lab::start().await?;
    let api = lab.crm().await?;
    let old = lab.login("alice", READ).await?;
    lab.idp.abort();
    let _ = lab.idp.await;
    let lab = Lab::bind(lab.issuer.trim_start_matches("http://")).await?;
    let fresh = lab.login("alice", READ).await?;
    for (user, status) in [(&old, 200), (&fresh, 200), (&old, 401)] {
        assert_eq!(get(&api, user).send().await?.status(), status);
    }
    Ok(())
}

#[tokio::test]
async fn crm_write_does_not_grant_read() -> Result<()> {
    let lab = Lab::start().await?;
    let api = lab.crm().await?;
    let writer = lab.login("alice", &["customers:write"]).await?;
    let url = format!("{api}/C001");
    let patch = writer
        .http
        .patch(&url)
        .bearer_auth(writer.access_token.secret());
    let result = patch.json(&json!({"contact":"张伟"})).send().await?;
    assert_eq!(result.status(), 200);
    assert_eq!(get(&url, &writer).send().await?.status(), 403);
    assert_eq!(get(&api, &writer).send().await?.status(), 403);
    Ok(())
}

#[tokio::test]
async fn crm_rejects_unexpired_token_when_offline_cache_expires() -> Result<()> {
    let lab = Lab::start().await?;
    let api = lab.crm().await?;
    let alice = lab.login("alice", READ).await?;
    lab.idp.abort();
    let _ = lab.idp.await;
    assert_eq!(get(&api, &alice).send().await?.status(), 200);

    // 只推进公钥缓存的 Tokio 时钟。JWT 使用的 UTC 时间不变，排除 AT 到期的影响。
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(301)).await;
    tokio::time::resume();
    let denied = get(&api, &alice).send().await?;
    assert_eq!(denied.status(), 401);
    assert_eq!(denied.json::<Value>().await?["error"], "invalid_token");
    Ok(())
}
