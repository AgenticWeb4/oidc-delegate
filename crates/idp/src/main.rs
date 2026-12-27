#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().without_time().init();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    let app = idp::app(listener.local_addr()?)?;
    println!(
        "OIDC Delegate · 本地身份提供商\nhttp://127.0.0.1:8080  ·  oidc-cli  ·  RS256\n请在另一个终端运行 cargo run -p cli -- login"
    );
    axum::serve(listener, app).await?;
    Ok(())
}
