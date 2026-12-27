use crate::Session;
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use reqwest::StatusCode;
use serde::Deserialize;
use std::io::{self, Write};

#[derive(Parser)]
#[command(name = "crm")]
pub enum Action {
    /// 列出我负责的客户
    List,
    /// 查看客户
    Get { id: String },
    /// 修改联系人
    Update {
        id: String,
        #[arg(long)]
        contact: String,
    },
    /// 复用同一次登录，默认只读
    Shell {
        #[arg(long)]
        write: bool,
    },
}

impl Action {
    pub fn scopes(&self) -> &'static [&'static str] {
        match self {
            Self::Update { .. } => &["customers:write"],
            Self::Shell { write: true } => &["customers:read", "customers:write"],
            _ => &["customers:read"],
        }
    }

    fn build_request(&self, http: &reqwest::Client) -> Result<reqwest::RequestBuilder> {
        let request = match self {
            Self::List => http.get(API),
            Self::Get { id } => http.get(endpoint(id)?),
            Self::Update { id, contact } => http
                .patch(endpoint(id)?)
                .json(&serde_json::json!({"contact":contact})),
            Self::Shell { .. } => bail!("已在交互模式中"),
        };
        Ok(request)
    }
}

#[derive(Deserialize)]
struct Customer {
    id: String,
    name: String,
    contact: String,
}

const API: &str = "http://127.0.0.1:8081/api/customers";

fn endpoint(id: &str) -> Result<String> {
    let valid = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric());
    ensure!(valid, "客户编号只接受英文字母和数字");
    Ok(format!("{API}/{id}"))
}

impl Session {
    pub async fn run(&self, action: Action) -> Result<()> {
        match action {
            Action::Shell { .. } => self.shell().await,
            _ => self.request(action).await,
        }
    }

    async fn request(&self, action: Action) -> Result<()> {
        let builder = action.build_request(&self.http)?;
        // IDT 留在 CLI 确认用户身份。CRM 只接收 AT，并独立判断能否操作客户。
        let request = builder.bearer_auth(self.access_token.secret()).build()?;
        if self.verbose {
            let method = request.method();
            let path = request.url().path();
            println!("→ {method} {path}\n  Authorization: Bearer [已隐藏]");
        }
        let hint = "无法访问 CRM，请检查 cargo run -p crm";
        let response = self.http.execute(request).await.context(hint)?;
        if self.verbose {
            println!("← {}", response.status())
        }
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED => bail!("401 令牌无效或已过期，请重新登录"),
            StatusCode::FORBIDDEN => bail!("403 权限不足，需要 {}", action.scopes().join(" ")),
            StatusCode::NOT_FOUND => bail!("404 未找到可访问的客户"),
            status => bail!("{status} 请检查请求参数"),
        }
        let rows: Vec<Customer> = if matches!(action, Action::List) {
            response.json().await?
        } else {
            vec![response.json().await?]
        };
        println!("\n客户编号    客户名称    联系人");
        for row in rows {
            println!("{:<12}{}    {}", row.id, row.name, row.contact)
        }
        Ok(())
    }

    async fn shell(&self) -> Result<()> {
        println!("\n可用命令  list · get C001 · update C001 --contact 张伟 · exit");
        loop {
            print!("\ncrm> ");
            io::stdout().flush()?;
            let mut line = String::new();
            if io::stdin().read_line(&mut line)? == 0 || line.trim() == "exit" {
                break;
            }
            if line.trim().is_empty() {
                continue;
            }
            let args = std::iter::once("crm").chain(line.split_whitespace());
            let action = match Action::try_parse_from(args) {
                Ok(action) => action,
                Err(error) => {
                    eprintln!("{error}");
                    continue;
                }
            };
            if let Err(error) = self.request(action).await {
                eprintln!("{error}");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_request_the_scope_for_their_endpoint() -> Result<()> {
        let http = reqwest::Client::new();
        for (command, scope, method, path) in [
            ("list", "customers:read", "GET", "/api/customers"),
            ("get C001", "customers:read", "GET", "/api/customers/C001"),
            (
                "update C001 --contact 张伟",
                "customers:write",
                "PATCH",
                "/api/customers/C001",
            ),
        ] {
            let action =
                Action::try_parse_from(std::iter::once("crm").chain(command.split_whitespace()))?;
            assert_eq!(action.scopes(), &[scope]);
            let request = action.build_request(&http)?.build()?;
            assert_eq!(request.method(), method);
            assert_eq!(request.url().path(), path);
        }
        Ok(())
    }

    #[test]
    fn shell_selects_session_scopes_without_sending_a_request() {
        let http = reqwest::Client::new();
        let read_only = Action::Shell { write: false };
        let writable = Action::Shell { write: true };
        assert_eq!(read_only.scopes(), &["customers:read"]);
        assert_eq!(writable.scopes(), &["customers:read", "customers:write"]);
        assert!(read_only.build_request(&http).is_err());
        assert!(writable.build_request(&http).is_err());
    }
}
