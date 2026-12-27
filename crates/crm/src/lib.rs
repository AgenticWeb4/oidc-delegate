mod authentication;
mod customers;
mod error;
mod jwks;

use anyhow::Context;
use axum::{Router, routing::get};
use customers::{Customer, read, update};
use std::sync::{Arc, RwLock};
use tokio::sync::Mutex;

type App = Arc<Crm>;
struct Crm {
    issuer: String,
    keys: Mutex<jwks::Keys>,
    customers: RwLock<Vec<Customer>>,
    verbose: bool,
}
impl Crm {
    fn log(&self, msg: &str) {
        if self.verbose {
            println!("{msg}")
        }
    }
}
pub async fn app(issuer: &str, verbose: bool) -> anyhow::Result<Router> {
    let keys = jwks::Keys::load(issuer)
        .await
        .context("无法加载公钥，请检查本地 IdP 是否启动")?;
    let app = Crm {
        issuer: issuer.into(),
        keys: keys.into(),
        customers: customers::seed().into(),
        verbose,
    };
    Ok(Router::new()
        .route("/api/customers", get(read))
        .route("/api/customers/{id}", get(read).patch(update))
        .with_state(Arc::new(app)))
}
