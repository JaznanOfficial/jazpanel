use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Notify;
use uuid::Uuid;

const MAX_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
const INLINE_DEFAULT_MS: u64 = 2000;

#[derive(Clone, Debug)]
pub struct JobSnapshot {
    pub id: String,
    pub title: String,
    pub cmd: String,
    pub status: String,
    pub exit_code: Option<i32>,
    pub output: String,
    pub created_at: String,
}

struct JobInner {
    id: String,
    title: String,
    cmd: String,
    status: String,
    exit_code: Option<i32>,
    output: String,
    created_at: String,
    notify: Arc<Notify>,
    child_id: Option<u32>,
}

#[derive(Clone, Default)]
pub struct JobManager {
    jobs: Arc<Mutex<HashMap<String, Arc<Mutex<JobInner>>>>>,
    counter: Arc<AtomicU64>,
}

impl JobManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn run_shell(
        &self,
        cmd: String,
        cwd: Option<String>,
        timeout_ms: Option<u64>,
        bg: bool,
        title: Option<String>,
        env: Option<HashMap<String, String>>,
    ) -> String {
        let id = format!(
            "{}-{}",
            self.counter.fetch_add(1, Ordering::Relaxed),
            &Uuid::new_v4().to_string()[..8]
        );
        let title = title.unwrap_or_else(|| truncate(&cmd, 48));
        let created_at = chrono::Utc::now().to_rfc3339();
        let notify = Arc::new(Notify::new());
        let inner = Arc::new(Mutex::new(JobInner {
            id: id.clone(),
            title: title.clone(),
            cmd: cmd.clone(),
            status: "running".into(),
            exit_code: None,
            output: String::new(),
            created_at: created_at.clone(),
            notify: notify.clone(),
            child_id: None,
        }));
        self.jobs.lock().insert(id.clone(), inner.clone());

        let worker = inner.clone();
        tokio::spawn(async move {
            let mut command = Command::new("/bin/bash");
            command
                .arg("-lc")
                .arg(&cmd)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            if let Some(cwd) = cwd {
                command.current_dir(cwd);
            }
            if let Some(env) = env {
                for (k, v) in env {
                    command.env(k, v);
                }
            }

            let mut child = match command.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let mut g = worker.lock();
                    g.status = "failed".into();
                    g.output = format!("failed to spawn: {e}");
                    g.notify.notify_waiters();
                    return;
                }
            };
            {
                let mut g = worker.lock();
                g.child_id = child.id();
            }

            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            let out_buf = Arc::new(Mutex::new(String::new()));
            let out_clone = out_buf.clone();
            let err_clone = out_buf.clone();

            let t_out = tokio::spawn(async move {
                if let Some(stdout) = stdout {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        append_capped(&out_clone, &format!("{line}\n"));
                    }
                }
            });
            let t_err = tokio::spawn(async move {
                if let Some(stderr) = stderr {
                    let mut lines = BufReader::new(stderr).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        append_capped(&err_clone, &format!("{line}\n"));
                    }
                }
            });

            let status = child.wait().await;
            let _ = t_out.await;
            let _ = t_err.await;
            let output = out_buf.lock().clone();
            {
                let mut g = worker.lock();
                g.output = output;
                match status {
                    Ok(s) => {
                        g.exit_code = s.code();
                        g.status = if s.success() {
                            "completed".into()
                        } else {
                            "failed".into()
                        };
                    }
                    Err(e) => {
                        g.status = "failed".into();
                        g.output.push_str(&format!("\nwait error: {e}"));
                    }
                }
                g.child_id = None;
                g.notify.notify_waiters();
            }
        });

        if bg {
            return format!("job started: {id} ({title})");
        }

        let wait_ms = timeout_ms.unwrap_or(INLINE_DEFAULT_MS);
        let notified = inner.lock().notify.clone();
        let _ = tokio::time::timeout(
            std::time::Duration::from_millis(wait_ms),
            notified.notified(),
        )
        .await;

        let snap = self.snapshot(&id).unwrap();
        if snap.status == "running" {
            format!(
                "job still running: {}\npartial output (use job tool to poll):\n{}",
                snap.id, snap.output
            )
        } else {
            format!(
                "status={}\nexit_code={:?}\n{}",
                snap.status, snap.exit_code, snap.output
            )
        }
    }

    pub fn snapshot(&self, id: &str) -> Option<JobSnapshot> {
        let job = self.jobs.lock().get(id)?.clone();
        let g = job.lock();
        Some(JobSnapshot {
            id: g.id.clone(),
            title: g.title.clone(),
            cmd: g.cmd.clone(),
            status: g.status.clone(),
            exit_code: g.exit_code,
            output: g.output.clone(),
            created_at: g.created_at.clone(),
        })
    }

    pub fn list(&self) -> Vec<JobSnapshot> {
        let jobs = self.jobs.lock();
        let mut out: Vec<_> = jobs
            .values()
            .map(|j| {
                let g = j.lock();
                JobSnapshot {
                    id: g.id.clone(),
                    title: g.title.clone(),
                    cmd: g.cmd.clone(),
                    status: g.status.clone(),
                    exit_code: g.exit_code,
                    output: g.output.clone(),
                    created_at: g.created_at.clone(),
                }
            })
            .collect();
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }

    pub fn kill(&self, id: &str) -> String {
        let Some(job) = self.jobs.lock().get(id).cloned() else {
            return format!("unknown job: {id}");
        };
        let child_id = job.lock().child_id;
        if let Some(pid) = child_id {
            let _ = std::process::Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status();
            let mut g = job.lock();
            if g.status == "running" {
                g.status = "killed".into();
                g.notify.notify_waiters();
            }
            format!("sent SIGTERM to job {id} (pid {pid})")
        } else {
            format!("job {id} is not running")
        }
    }

    pub fn poll(&self, id: &str, cursor: Option<usize>, limit: Option<usize>) -> String {
        let Some(snap) = self.snapshot(id) else {
            return format!("unknown job: {id}");
        };
        let lines: Vec<&str> = snap.output.lines().collect();
        let limit = limit.unwrap_or(200).min(2000);
        let end = lines.len();
        let start = cursor.unwrap_or(end.saturating_sub(limit)).min(end);
        let page_end = (start + limit).min(end);
        let page = lines[start..page_end].join("\n");
        format!(
            "id={}\ntitle={}\nstatus={}\nexit_code={:?}\ncursor_start={start}\ncursor_next={page_end}\ntotal_lines={}\n---\n{page}",
            snap.id, snap.title, snap.status, snap.exit_code, lines.len()
        )
    }
}

fn append_capped(buf: &Arc<Mutex<String>>, chunk: &str) {
    let mut g = buf.lock();
    if g.len() >= MAX_OUTPUT_BYTES {
        return;
    }
    let remain = MAX_OUTPUT_BYTES - g.len();
    if chunk.len() > remain {
        g.push_str(&chunk[..remain]);
        g.push_str("\n...[truncated]...\n");
    } else {
        g.push_str(chunk);
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n.saturating_sub(1)).collect::<String>())
    }
}
