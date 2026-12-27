use crate::{App, authentication::Principal, error::error};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response, Result},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize)]
pub struct Customer {
    id: &'static str,
    name: &'static str,
    contact: String,
    owner_id: &'static str,
}

pub fn seed() -> Vec<Customer> {
    let row = |id, name, contact: &str, owner_id| Customer {
        id,
        name,
        contact: contact.into(),
        owner_id,
    };
    vec![
        row("C001", "星河科技", "张明", "usr_001"),
        row("C002", "远山制造", "李芳", "usr_001"),
        row("C003", "云帆物流", "王强", "usr_002"),
        row("C004", "青禾商业", "陈静", "usr_002"),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    contact: String,
}

pub async fn read(
    user: Principal,
    State(app): State<App>,
    id: Option<Path<String>>,
) -> Result<Response> {
    user.require(&app, "customers:read")?;
    let rows = app.customers.read().unwrap();
    let Some(Path(id)) = id else {
        let owned: Vec<_> = rows.iter().filter(|c| c.owner_id == user.sub).collect();
        return Ok(Json(owned).into_response());
    };
    let index = app.owned_customer_index(&rows, &user, &id)?;
    Ok(Json(&rows[index]).into_response())
}

impl crate::Crm {
    // Scope 决定能做什么，负责人决定能对哪一条数据做。两种查找失败都返回 404。
    fn owned_customer_index(&self, rows: &[Customer], user: &Principal, id: &str) -> Result<usize> {
        let Some(index) = rows
            .iter()
            .position(|c| c.owner_id == user.sub && c.id == id)
        else {
            self.log("  客户归属 · 无可访问记录");
            return Err(error(StatusCode::NOT_FOUND, "not_found").into());
        };
        self.log("  客户归属 · 匹配");
        Ok(index)
    }
}

pub async fn update(
    user: Principal,
    State(app): State<App>,
    Path(id): Path<String>,
    Json(change): Json<Update>,
) -> Result<Json<Customer>> {
    user.require(&app, "customers:write")?;
    let contact = change.contact.trim();
    if contact.is_empty() || contact.chars().count() > 64 || contact.chars().any(char::is_control) {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_contact").into());
    }
    let mut rows = app.customers.write().unwrap();
    let index = app.owned_customer_index(&rows, &user, &id)?;
    rows[index].contact = contact.into();
    Ok(Json(rows[index].clone()))
}
