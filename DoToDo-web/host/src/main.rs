use clap::Parser;
use dotodo_web_host::{build_host_app, config::HostConfig};
use std::net::SocketAddr;
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();

    let cfg = HostConfig::parse();
    let addr: SocketAddr = format!("{}:{}", cfg.bind, cfg.port).parse()?;
    let app = build_host_app(&cfg);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(
        %addr,
        dist = %cfg.dist.display(),
        api_base = %cfg.effective_api_base(),
        "dotodo-web-host listening"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;

    Ok(())
}
