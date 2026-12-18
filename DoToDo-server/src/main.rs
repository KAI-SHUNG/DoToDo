use clap::Parser;
use dotodo_server::{
    api::openapi::ApiDoc,
    build_app,
    cli::{Cli, Commands},
    clock::SystemClock,
    config::Config,
    security::{SecretBox, hash_password},
    state::AppState,
    store::SqliteStore,
};
use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Arc;
use tracing_subscriber::{EnvFilter, fmt};
use utoipa::OpenApi;

fn init_tracing(level: &str, format: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    if format == "json" {
        fmt().with_env_filter(filter).json().init();
    } else {
        fmt().with_env_filter(filter).init();
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Openapi { out } => {
            let json = ApiDoc::openapi().to_pretty_json()?;
            if let Some(path) = out {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, format!("{json}\n"))?;
                println!("OpenAPI spec written to {}", path.display());
            } else {
                println!("{json}");
            }
        }
        Commands::HashPassword { password } => {
            let pw = match password {
                Some(p) => p,
                None => {
                    print!("Enter password: ");
                    io::stdout().flush()?;
                    let mut buf = String::new();
                    io::stdin().read_line(&mut buf)?;
                    buf.trim_end_matches(['\r', '\n']).to_string()
                }
            };
            if pw.is_empty() {
                eprintln!("Password cannot be empty");
                std::process::exit(1);
            }
            let hash = hash_password(&pw)?;
            println!("{hash}");
        }
        Commands::CheckConfig { config } => {
            let cfg = Config::load(config.as_deref())?;
            println!("{}", serde_json::to_string_pretty(&cfg.redacted_summary())?);
            if cfg.auth.password_hash.is_empty() {
                eprintln!("WARNING: auth.password_hash is empty (server will refuse to start)");
                std::process::exit(1);
            }
        }
        Commands::Migrate { config } => {
            let cfg = Config::load(config.as_deref())?;
            let store = SqliteStore::connect_file(&cfg.db_path()).await?;
            store.migrate().await?;
            println!("Migrations applied to {}", cfg.db_path().display());
        }
        Commands::RotatePassword { config } => {
            let cfg = Config::load(config.as_deref())?;
            let store = SqliteStore::connect_file(&cfg.db_path()).await?;
            store.migrate().await?;
            let epoch = store.bump_password_epoch().await?;
            println!("password_epoch incremented to {epoch}; all existing device sessions invalidated.");
        }
        Commands::Serve {
            config,
            port,
            bind,
            no_migrate,
        } => {
            let mut cfg = Config::load(config.as_deref())?;
            if let Some(p) = port {
                cfg.server.port = p;
            }
            if let Some(b) = bind {
                cfg.server.bind = b;
            }
            init_tracing(&cfg.log.level, &cfg.log.format);

            if cfg.auth.password_hash.is_empty() {
                tracing::error!(
                    "auth.password_hash is not configured; run `dotodo-server hash-password` and set DOTODO_AUTH__PASSWORD_HASH or server.toml"
                );
                std::process::exit(1);
            }

            let store = SqliteStore::connect_file(&cfg.db_path()).await?;
            if !no_migrate {
                store.migrate().await?;
            }
            let secret_box = SecretBox::load_or_create(&cfg.secret_key_path())?;
            let clock = Arc::new(SystemClock);
            let addr: SocketAddr = format!("{}:{}", cfg.server.bind, cfg.server.port).parse()?;
            let state = AppState::new(cfg, store, clock, secret_box);

            let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
            let sched = state.scheduler.clone();
            let sched_handle = tokio::spawn(async move {
                sched.run(shutdown_rx).await;
            });

            let app = build_app(state);
            let listener = tokio::net::TcpListener::bind(addr).await?;
            tracing::info!(%addr, "dotodo-server listening");

            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
                .with_graceful_shutdown(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    tracing::info!("shutdown signal received");
                    let _ = shutdown_tx.send(true);
                })
                .await?;

            let _ = sched_handle.await;
        }
    }

    Ok(())
}
