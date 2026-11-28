use std::path::PathBuf;

use anyhow::{Context, Result, bail};

#[derive(Clone, Debug)]
pub struct Config {
    pub data_dir: PathBuf,
    pub bind: String,
    pub public_url: String,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let data_dir = std::env::var("HOSTMCP_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| default_data_dir());

        let bind = std::env::var("HOSTMCP_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into());

        let public_url = std::env::var("HOSTMCP_PUBLIC_URL")
            .unwrap_or_else(|_| format!("http://{}", bind));

        let public_url = public_url.trim_end_matches('/').to_string();
        if !(public_url.starts_with("http://") || public_url.starts_with("https://")) {
            bail!("HOSTMCP_PUBLIC_URL must start with http:// or https://");
        }

        Ok(Self {
            data_dir,
            bind,
            public_url,
        })
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("hostmcp.db")
    }

    pub fn ensure_data_dir(&self) -> Result<()> {
        std::fs::create_dir_all(&self.data_dir)
            .with_context(|| format!("create data dir {}", self.data_dir.display()))?;
        Ok(())
    }

    pub fn mcp_url(&self) -> String {
        format!("{}/mcp", self.public_url)
    }

    pub fn resource_metadata_url(&self) -> String {
        format!(
            "{}/.well-known/oauth-protected-resource/mcp",
            self.public_url
        )
    }
}

fn default_data_dir() -> PathBuf {
    if PathBuf::from("/var/lib/hostmcp").is_dir()
        || std::env::var("USER").as_deref() == Ok("hostmcp")
    {
        return PathBuf::from("/var/lib/hostmcp");
    }
    dirs_fallback()
}

fn dirs_fallback() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/hostmcp");
    }
    PathBuf::from("./data")
}
