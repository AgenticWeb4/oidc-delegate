use crate::{authorize::Request, signing, users::User};
use openidconnect::{CsrfToken, core::CoreRsaPrivateSigningKey};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const CLIENT: &str = "oidc-cli";
pub type App = Arc<Provider>;
pub struct Provider {
    pub issuer: String,
    pub key: CoreRsaPrivateSigningKey,
    pub logins: Store<Pending>,
    pub codes: Store<Grant>,
}

pub struct Pending {
    pub request: Request,
    pub cookie: String,
}
pub struct Grant {
    pub request: Request,
    pub user: User,
}

impl Provider {
    pub fn new(address: SocketAddr) -> anyhow::Result<Self> {
        Ok(Self {
            issuer: format!("http://{address}"),
            key: signing::generate()?,
            logins: Store::new(300),
            codes: Store::new(60),
        })
    }
}

pub fn random() -> String {
    CsrfToken::new_random_len(32).secret().clone()
}

// 仅保存短期数据。插入时清理过期记录，取出时再次检查有效期。
pub struct Store<T> {
    ttl: Duration,
    entries: Mutex<HashMap<String, (Instant, T)>>,
}
impl<T> Store<T> {
    fn new(seconds: u64) -> Self {
        Self {
            ttl: Duration::from_secs(seconds),
            entries: Mutex::default(),
        }
    }
    pub fn insert(&self, value: T) -> String {
        let id = random();
        let mut entries = self.entries.lock().unwrap();
        let now = Instant::now();
        entries.retain(|_, (deadline, _)| *deadline > now);
        entries.insert(id.clone(), (now + self.ttl, value));
        id
    }
    // 检查与删除共用一把锁，两个并发请求不能同时取得同一份凭证。
    pub fn take_if(&self, id: &str, check: impl FnOnce(&T) -> bool) -> Option<T> {
        let mut entries = self.entries.lock().unwrap();
        let (deadline, value) = entries.get(id)?;
        if *deadline <= Instant::now() || !check(value) {
            return None;
        }
        entries.remove(id).map(|(_, value)| value)
    }
}

#[test]
fn expired_record_cannot_be_used() {
    let store = Store::new(0);
    let id = store.insert(42);
    assert!(store.take_if(&id, |_| true).is_none());
}
