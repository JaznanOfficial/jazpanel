use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("open sqlite {}", path.display()))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode=WAL;
            PRAGMA foreign_keys=ON;

            CREATE TABLE IF NOT EXISTS users (
                username TEXT PRIMARY KEY NOT NULL,
                password_hash TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS oauth_clients (
                client_id TEXT PRIMARY KEY NOT NULL,
                client_secret_hash TEXT,
                client_name TEXT,
                redirect_uris TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS auth_codes (
                code TEXT PRIMARY KEY NOT NULL,
                client_id TEXT NOT NULL,
                redirect_uri TEXT NOT NULL,
                scope TEXT,
                code_challenge TEXT,
                code_challenge_method TEXT,
                username TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                used INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS tokens (
                access_token_hash TEXT PRIMARY KEY NOT NULL,
                refresh_token_hash TEXT UNIQUE,
                client_id TEXT NOT NULL,
                username TEXT NOT NULL,
                scope TEXT,
                access_expires_at TEXT NOT NULL,
                refresh_expires_at TEXT NOT NULL,
                revoked INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                at TEXT NOT NULL,
                username TEXT,
                tool TEXT NOT NULL,
                detail TEXT NOT NULL
            );
            ",
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = self.conn.lock();
        f(&conn)
    }

    pub fn with_conn_mut<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = self.conn.lock();
        f(&conn)
    }

    pub fn set_user(&self, username: &str, password_hash: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.with_conn_mut(|conn| {
            conn.execute("DELETE FROM users", [])?;
            conn.execute(
                "INSERT INTO users (username, password_hash, created_at) VALUES (?1, ?2, ?3)",
                params![username, password_hash, now],
            )?;
            // Changing password invalidates sessions
            conn.execute("UPDATE tokens SET revoked = 1", [])?;
            Ok(())
        })
    }

    pub fn get_user(&self) -> Result<Option<(String, String)>> {
        self.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT username, password_hash FROM users LIMIT 1",
                    [],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?;
            Ok(row)
        })
    }

    pub fn revoke_all_sessions(&self) -> Result<usize> {
        self.with_conn_mut(|conn| {
            let n = conn.execute("UPDATE tokens SET revoked = 1 WHERE revoked = 0", [])?;
            Ok(n)
        })
    }

    pub fn audit(&self, username: Option<&str>, tool: &str, detail: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        self.with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO audit_log (at, username, tool, detail) VALUES (?1, ?2, ?3, ?4)",
                params![now, username, tool, detail],
            )?;
            Ok(())
        })
    }
}
