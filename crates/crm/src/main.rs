use clap::Parser;

#[derive(Parser)]
#[command(about = "本机 CRM 资源服务器")]
struct Args {
    /// 显示认证和权限判定，不打印凭证
    #[arg(long)]
    verbose: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let port = std::env::var("OIDC_PORT")
        .unwrap_or_else(|_| "8080".into())
        .parse::<std::num::NonZeroU16>()?;
    let app = crm::app(&format!("http://127.0.0.1:{port}"), args.verbose).await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8081").await?;
    println!("CRM · http://127.0.0.1:8081 · crm-api\n已缓存 IdP 公钥，已加载 4 条客户记录。");
    axum::serve(listener, app).await?;
    Ok(())
}
