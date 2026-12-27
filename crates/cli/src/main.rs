use clap::{Parser, Subcommand};
use cli::crm;
use std::process::ExitCode;

#[derive(Parser)]
#[command(about = "本地 OIDC 登录与 CRM 资源访问实验")]
struct Args {
    /// 显示脱敏的协议字段
    #[arg(long, global = true)]
    verbose: bool,
    /// 手动打开授权地址
    #[arg(long, global = true)]
    no_browser: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 仅验证登录身份
    Login,
    /// 登录并访问本机客户管理系统
    #[command(subcommand)]
    Crm(crm::Action),
}

async fn run() -> anyhow::Result<()> {
    let args = Args::parse();
    let port = std::env::var("OIDC_PORT").unwrap_or_else(|_| "8080".into());
    let issuer = format!("http://127.0.0.1:{}", port.parse::<std::num::NonZeroU16>()?);
    let open = |url: url::Url| {
        if args.no_browser || open::that(url.as_str()).is_err() {
            println!("请在本机浏览器打开以下地址（仅本次有效，请勿分享）\n{url}");
        }
    };
    match args.command {
        Command::Login => cli::login(&issuer, args.verbose, open).await.map(drop),
        Command::Crm(action) => {
            let scopes = action.scopes();
            println!("申请权限  {}", scopes.join(" "));
            let session = cli::session(&issuer, args.verbose, scopes, open).await?;
            session.run(action).await
        }
    }
}
#[tokio::main]
async fn main() -> ExitCode {
    if let Err(error) = run().await {
        eprintln!("\n{}  {error:#}", console::style("操作失败").red());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
