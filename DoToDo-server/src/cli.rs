use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "dotodo-server", version, about = "DoToDo backend API and reminder server")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Start the HTTP API server and reminder scheduler
    Serve {
        #[arg(long, env = "DOTODO_CONFIG")]
        config: Option<PathBuf>,
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        bind: Option<String>,
        #[arg(long, default_value_t = false)]
        no_migrate: bool,
    },
    /// Generate an Argon2id password hash
    HashPassword {
        /// Optional password via flag/env (if omitted, reads from stdin)
        #[arg(long)]
        password: Option<String>,
    },
    /// Run pending SQLite migrations
    Migrate {
        #[arg(long, env = "DOTODO_CONFIG")]
        config: Option<PathBuf>,
    },
    /// Export OpenAPI 3.1 specification JSON
    Openapi {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate configuration and print effective redacted values
    CheckConfig {
        #[arg(long, env = "DOTODO_CONFIG")]
        config: Option<PathBuf>,
    },
    /// Increment password_epoch to invalidate all existing device sessions
    RotatePassword {
        #[arg(long, env = "DOTODO_CONFIG")]
        config: Option<PathBuf>,
    },
}
