use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::*,
    schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;
use tracing::info;

use crate::AppState;

const MAX_READ_BYTES: u64 = 512 * 1024;
const MAX_WRITE_BYTES: usize = 512 * 1024;

#[derive(Clone)]
pub struct HostMcp {
    state: Arc<AppState>,
    tool_router: ToolRouter<Self>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ShellParams {
    /// Shell command to run via /bin/bash -lc
    pub cmd: String,
    /// Working directory
    pub cwd: Option<String>,
    /// Max milliseconds to wait before returning a job id (default 2000)
    pub timeout: Option<u64>,
    /// If true, return immediately with a job id
    pub bg: Option<bool>,
    /// Optional job title
    pub title: Option<String>,
    /// Extra environment variables
    pub env: Option<HashMap<String, String>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FsParams {
    /// One of: read, write, list, stat, mkdir, rm
    pub action: String,
    /// Absolute or relative filesystem path
    pub path: String,
    /// Content for write
    pub content: Option<String>,
    /// Recursive for rm/mkdir
    pub recursive: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct JobParams {
    /// One of: poll, list, kill
    pub action: Option<String>,
    /// Job id
    pub id: Option<String>,
    /// Line cursor for poll
    pub cursor: Option<usize>,
    /// Max lines for poll
    pub limit: Option<usize>,
}

#[tool_router]
impl HostMcp {
    pub fn new(state: Arc<AppState>) -> Self {
        Self {
            state,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        name = "shell",
        description = "Run a shell command on this host. Short commands return output inline; longer ones return a job id to poll with the job tool."
    )]
    async fn shell(&self, Parameters(p): Parameters<ShellParams>) -> Result<CallToolResult, McpError> {
        let detail = truncate_detail(&p.cmd, 200);
        let _ = self.state.oauth.db().audit(None, "shell", &detail);
        info!(cmd = %p.cmd, "shell tool");
        let out = self
            .state
            .jobs
            .run_shell(
                p.cmd,
                p.cwd,
                p.timeout,
                p.bg.unwrap_or(false),
                p.title,
                p.env,
            )
            .await;
        Ok(CallToolResult::success(vec![ContentBlock::text(out)]))
    }

    #[tool(
        name = "fs",
        description = "Filesystem operations: read, write, list, stat, mkdir, rm"
    )]
    async fn fs(&self, Parameters(p): Parameters<FsParams>) -> Result<CallToolResult, McpError> {
        let detail = format!("{} {}", p.action, p.path);
        let _ = self.state.oauth.db().audit(None, "fs", &detail);
        let result = match p.action.as_str() {
            "read" => fs_read(&p.path),
            "write" => fs_write(&p.path, p.content.as_deref().unwrap_or("")),
            "list" => fs_list(&p.path),
            "stat" => fs_stat(&p.path),
            "mkdir" => fs_mkdir(&p.path, p.recursive.unwrap_or(false)),
            "rm" => fs_rm(&p.path, p.recursive.unwrap_or(false)),
            other => Err(format!("unknown action: {other}")),
        };
        match result {
            Ok(text) => Ok(CallToolResult::success(vec![ContentBlock::text(text)])),
            Err(e) => Ok(CallToolResult::error(vec![ContentBlock::text(e)])),
        }
    }

    #[tool(
        name = "job",
        description = "Manage background shell jobs: poll, list, or kill"
    )]
    async fn job(&self, Parameters(p): Parameters<JobParams>) -> Result<CallToolResult, McpError> {
        let action = p.action.as_deref().unwrap_or("list");
        let _ = self.state.oauth.db().audit(None, "job", action);
        let text = match action {
            "list" => {
                let jobs = self.state.jobs.list();
                if jobs.is_empty() {
                    "no jobs".into()
                } else {
                    jobs.into_iter()
                        .map(|j| {
                            format!(
                                "{} [{}] {} exit={:?} — {}",
                                j.id, j.status, j.title, j.exit_code, j.cmd
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            "poll" => {
                let Some(id) = p.id.as_deref() else {
                    return Ok(CallToolResult::error(vec![ContentBlock::text(
                        "id is required for poll",
                    )]));
                };
                self.state.jobs.poll(id, p.cursor, p.limit)
            }
            "kill" => {
                let Some(id) = p.id.as_deref() else {
                    return Ok(CallToolResult::error(vec![ContentBlock::text(
                        "id is required for kill",
                    )]));
                };
                self.state.jobs.kill(id)
            }
            other => format!("unknown action: {other}"),
        };
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for HostMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_protocol_version(ProtocolVersion::V_2025_03_26)
            .with_server_info(
                Implementation::new("hostmcp", env!("CARGO_PKG_VERSION")).with_title("HostMCP"),
            )
            .with_instructions(
                "You have shell, filesystem, and job tools on this Linux host. Prefer fs for file edits; use shell for commands; use job to poll long-running work.",
            )
    }
}

fn truncate_detail(s: &str, n: usize) -> String {
    if s.len() <= n {
        s.to_string()
    } else {
        format!("{}…", &s[..n])
    }
}

fn fs_read(path: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_READ_BYTES {
        return Err(format!(
            "file too large ({} bytes, max {MAX_READ_BYTES})",
            meta.len()
        ));
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

fn fs_write(path: &str, content: &str) -> Result<String, String> {
    if content.len() > MAX_WRITE_BYTES {
        return Err(format!(
            "content too large ({} bytes, max {MAX_WRITE_BYTES})",
            content.len()
        ));
    }
    if let Some(parent) = PathBuf::from(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, content).map_err(|e| e.to_string())?;
    Ok(format!("wrote {} bytes to {path}", content.len()))
}

fn fs_list(path: &str) -> Result<String, String> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta = entry.metadata().ok();
        let kind = if meta.as_ref().map(|m| m.is_dir()).unwrap_or(false) {
            "dir"
        } else {
            "file"
        };
        let size = meta.map(|m| m.len()).unwrap_or(0);
        entries.push(format!(
            "{kind}\t{size}\t{}",
            entry.file_name().to_string_lossy()
        ));
    }
    entries.sort();
    Ok(entries.join("\n"))
}

fn fs_stat(path: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    Ok(format!(
        "path={path}\nis_dir={}\nis_file={}\nlen={}\nreadonly={}",
        meta.is_dir(),
        meta.is_file(),
        meta.len(),
        meta.permissions().readonly()
    ))
}

fn fs_mkdir(path: &str, recursive: bool) -> Result<String, String> {
    if recursive {
        std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
    } else {
        std::fs::create_dir(path).map_err(|e| e.to_string())?;
    }
    Ok(format!("created directory {path}"))
}

fn fs_rm(path: &str, recursive: bool) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        if recursive {
            std::fs::remove_dir_all(path).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_dir(path).map_err(|e| e.to_string())?;
        }
    } else {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(format!("removed {path}"))
}
