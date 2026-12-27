#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().without_time().init();
    let port = std::env::var("OIDC_PORT")
        .unwrap_or_else(|_| "8080".into())
        .parse::<std::num::NonZeroU16>()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port.get())).await?;
    let app = idp::app(listener.local_addr()?)?;
    println!(
        "OIDC Delegate · 本地身份提供商\nhttp://127.0.0.1:{port}  ·  oidc-cli  ·  RS256\n请在另一个终端运行 cargo run -p cli -- login"
    );
    axum::serve(listener, app).await?;
    Ok(())
}
