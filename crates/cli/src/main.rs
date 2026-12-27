use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "本地 OIDC 登录实验")]
struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// 使用浏览器登录本机 IdP
    Login {
        /// 显示脱敏的协议字段
        #[arg(long)]
        verbose: bool,
        /// 手动打开授权地址
        #[arg(long)]
        no_browser: bool,
    },
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let Command::Login {
        verbose,
        no_browser,
    } = Args::parse().command;
    let result = cli::login("http://127.0.0.1:8080", verbose, move |url| {
        if no_browser || open::that(url.as_str()).is_err() {
            println!("请在本机浏览器打开以下地址（仅本次有效，请勿分享）\n{url}");
        }
    })
    .await;
    match result {
        Ok(_) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("\n{}  {error:#}", console::style("登录失败").red());
            std::process::ExitCode::FAILURE
        }
    }
}
