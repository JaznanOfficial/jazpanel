mod config;
mod db;
mod jobs;
mod mcp;
mod oauth;
mod server;
mod ui;

use std::io::{Write, stdin, stdout};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::db::Db;
use crate::jobs::JobManager;
use crate::oauth::OAuthStore;

pub struct AppState {
    pub config: Config,
    pub oauth: OAuthStore,
    pub jobs: JobManager,
}

#[derive(Parser, Debug)]
#[command(name = "hostmcp", version, about = "One-command remote MCP agent for your Linux server")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the HTTP + MCP server
    Serve,
    /// Set the single admin username/password (prompts for password)
    SetAuth {
        username: String,
        #[arg(long, env = "HOSTMCP_PASSWORD")]
        password: Option<String>,
    },
    Status,
    Sessions {
        #[command(subcommand)]
        action: SessionCmd,
    },
    Version,
}

#[derive(Subcommand, Debug)]
enum SessionCmd {
    Revoke,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Serve => cmd_serve().await?,
        Commands::SetAuth { username, password } => cmd_set_auth(&username, password)?,
        Commands::Status => cmd_status()?,
        Commands::Sessions {
            action: SessionCmd::Revoke,
        } => cmd_sessions_revoke()?,
        Commands::Version => {
            println!("hostmcp {}", env!("CARGO_PKG_VERSION"));
        }
    }
    Ok(())
}

fn open_store() -> Result<(Config, OAuthStore)> {
    let config = Config::from_env()?;
    config.ensure_data_dir()?;
    let db = Db::open(&config.db_path())?;
    Ok((config, OAuthStore::new(db)))
}

async fn cmd_serve() -> Result<()> {
    let (config, oauth) = open_store()?;
    if !oauth.has_user()? {
        tracing::warn!("no admin yet — open {} to create one", config.public_url);
    }
    let state = Arc::new(AppState {
        config,
        oauth,
        jobs: JobManager::new(),
    });
    server::run(state).await
}

fn cmd_set_auth(username: &str, password: Option<String>) -> Result<()> {
    if username.trim().is_empty() {
        bail!("username must not be empty");
    }
    let password = match password {
        Some(p) if !p.is_empty() => p,
        _ => {
            eprint!("Password: ");
            let _ = stdout().flush();
            let p = rpassword::read_password().context("read password")?;
            if p.is_empty() {
                bail!("password must not be empty");
            }
            eprint!("Confirm password: ");
            let _ = stdout().flush();
            let p2 = rpassword::read_password().context("read password confirm")?;
            if p != p2 {
                bail!("passwords do not match");
            }
            let _ = stdin();
            p
        }
    };
    let (_config, oauth) = open_store()?;
    oauth.set_password(username, &password)?;
    println!("auth set for user `{username}` (existing sessions revoked)");
    Ok(())
}

fn cmd_status() -> Result<()> {
    let (config, oauth) = open_store()?;
    let user = oauth
        .has_user()?
        .then(|| oauth.db().get_user().ok().flatten().map(|(u, _)| u))
        .flatten();
    println!("data_dir:  {}", config.data_dir.display());
    println!("db:        {}", config.db_path().display());
    println!("bind:      {}", config.bind);
    println!("public:    {}", config.public_url);
    println!("mcp:       {}", config.mcp_url());
    println!(
        "user:      {}",
        user.as_deref().unwrap_or("(not configured — open setup UI)")
    );
    Ok(())
}

fn cmd_sessions_revoke() -> Result<()> {
    let (_config, oauth) = open_store()?;
    let n = oauth.db().revoke_all_sessions()?;
    println!("revoked {n} token row(s)");
    Ok(())
}
