use crate::{authorize::Request, signing, users::User};
use moka::sync::Cache;
use openidconnect::CsrfToken;
use std::{sync::Arc, time::Duration};

pub const CLIENT: &str = "oidc-cli";
pub const LOGIN_TTL_SECONDS: u64 = 300;
pub const CODE_TTL_SECONDS: u64 = 60;

pub type App = Arc<Provider>;
pub struct Provider {
    pub issuer: String,
    pub key: signing::Keys,
    pub logins: Cache<String, Pending>,
    pub codes: Cache<String, Grant>,
}

#[derive(Clone)]
pub struct Pending {
    pub request: Request,
    pub cookie: String,
}
#[derive(Clone)]
pub struct Grant {
    pub request: Request,
    pub user: User,
}

pub fn store<T: Clone + Send + Sync + 'static>(seconds: u64) -> Cache<String, T> {
    Cache::builder()
        .time_to_live(Duration::from_secs(seconds))
        .build()
}

// 按 key 串行执行，过期或不匹配时不发放凭证。仅消费一次。
pub fn take_if<T: Clone + Send + Sync + 'static>(
    cache: &Cache<String, T>,
    key: &str,
    check: impl FnOnce(&T) -> bool,
) -> Option<T> {
    use moka::ops::compute::{CompResult, Op};
    let result = cache.entry_by_ref(key).and_compute_with(|entry| {
        if entry.is_some_and(|e| check(e.value())) {
            Op::Remove
        } else {
            Op::Nop
        }
    });
    match result {
        CompResult::Removed(entry) => Some(entry.into_value()),
        _ => None,
    }
}

pub fn random() -> String {
    CsrfToken::new_random_len(32).secret().clone()
}

#[test]
fn expired_record_cannot_be_used() {
    let cache = store(0);
    cache.insert("expired".into(), 42);
    assert!(take_if(&cache, "expired", |_| true).is_none());
}
