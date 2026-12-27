use crate::Identity;
use console::style;

pub struct Display {
    pub verbose: bool,
}

impl Display {
    pub fn step(&self, n: u8, title: &str) {
        println!(
            "\n  {}  {}",
            style(format!("{n}/6")).dim(),
            style(title).bold()
        );
    }

    pub fn field(&self, name: &str, value: &str) {
        if self.verbose {
            println!("       {name:<24} {value}")
        }
    }

    pub fn authorization_fields(&self, url: &url::Url) {
        for (name, value) in url.query_pairs() {
            match name.as_ref() {
                "state" | "nonce" | "code_challenge" => self.field(&name, "[已隐藏]"),
                _ => self.field(&name, &value),
            }
        }
    }

    pub fn success(&self, user: &Identity, access_token_seconds: u64) {
        println!("\n{}\n", style("登录成功").green().bold());
        println!(
            "  用户       {}\n  邮箱       {}\n  Subject    {}\n  Issuer     {}\n  Client     oidc-cli",
            user.name.as_deref().unwrap_or("未提供"),
            user.email.as_deref().unwrap_or("未提供"),
            user.subject,
            user.issuer
        );
        println!(
            "\n  Access Token    Bearer · {access_token_seconds} 秒\n  ID Token        RS256  · {} 秒",
            user.lifetime
        );
        if !self.verbose {
            println!("\n使用 login --verbose 查看协议字段。")
        }
    }
}
