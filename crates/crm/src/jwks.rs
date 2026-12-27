use anyhow::{Context, Result, ensure};
use jsonwebtoken::{DecodingKey, jwk::JwkSet};
use reqwest::{Client, redirect::Policy};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;
use tokio::time::Instant;

// 第一阶段只有 CLI 验证身份。CRM 自己获取可信公钥，不接受客户端提供的密钥地址。
pub struct Keys {
    http: Client,
    uri: String,
    set: JwkSet,
    expires: Instant,
    retry: Instant,
}

async fn fetch<T: DeserializeOwned>(client: &Client, url: &str) -> Result<T> {
    let response = client.get(url).send().await?.error_for_status()?;
    Ok(response.json().await?)
}

impl Keys {
    pub async fn load(issuer: &str) -> Result<Self> {
        let local = Client::builder().no_proxy().redirect(Policy::none());
        let http = local.timeout(Duration::from_secs(3)).build()?;
        let config = format!("{issuer}/.well-known/openid-configuration");
        let meta: Value = fetch(&http, &config).await?;
        let uri = format!("{issuer}/jwks");
        ensure!(meta["issuer"] == issuer, "发现文档的签发方不符");
        ensure!(meta["jwks_uri"] == uri, "公钥地址不符");
        let now = Instant::now();
        let mut keys = Self {
            http,
            uri,
            set: JwkSet { keys: vec![] },
            expires: now,
            retry: now,
        };
        keys.refresh().await?;
        Ok(keys)
    }

    async fn refresh(&mut self) -> Result<()> {
        let next: JwkSet = fetch(&self.http, &self.uri).await?;
        ensure!(!next.keys.is_empty(), "空 JWKS");
        self.set = next;
        self.expires = Instant::now() + Duration::from_secs(300);
        Ok(())
    }

    pub async fn find(&mut self, kid: &str) -> Result<DecodingKey> {
        let now = Instant::now();
        if now >= self.expires || self.set.find(kid).is_none() {
            ensure!(now >= self.retry, "刷新冷却中");
            self.retry = now + Duration::from_secs(5);
            self.refresh().await?;
        }
        let jwk = self.set.find(kid).context("未知 kid")?;
        Ok(DecodingKey::from_jwk(jwk)?)
    }
}
