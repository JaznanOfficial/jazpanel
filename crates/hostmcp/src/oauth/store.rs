use anyhow::{Context, Result, bail};
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use rand::Rng;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::db::Db;

#[derive(Clone)]
pub struct OAuthStore {
    db: Db,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegisteredClient {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub client_name: Option<String>,
    pub redirect_uris: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct TokenInfo {
    pub username: String,
    pub client_id: String,
    pub scope: Option<String>,
}

impl OAuthStore {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    pub fn set_password(&self, username: &str, password: &str) -> Result<()> {
        let salt = SaltString::generate(&mut OsRng);
        let hash = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| anyhow::anyhow!("hash password: {e}"))?
            .to_string();
        self.db.set_user(username, &hash)?;
        Ok(())
    }

    pub fn verify_password(&self, username: &str, password: &str) -> Result<bool> {
        let Some((stored_user, hash)) = self.db.get_user()? else {
            return Ok(false);
        };
        if stored_user != username {
            return Ok(false);
        }
        let parsed =
            PasswordHash::new(&hash).map_err(|e| anyhow::anyhow!("parse password hash: {e}"))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    }

    pub fn has_user(&self) -> Result<bool> {
        Ok(self.db.get_user()?.is_some())
    }

    pub fn register_client(
        &self,
        client_name: Option<String>,
        redirect_uris: Vec<String>,
    ) -> Result<RegisteredClient> {
        if redirect_uris.is_empty() {
            bail!("at least one redirect_uri is required");
        }
        let client_id = format!("client-{}", uuid::Uuid::new_v4());
        let client_secret = random_string(32);
        let secret_hash = hash_token(&client_secret);
        let now = Utc::now().to_rfc3339();
        let uris = serde_json::to_string(&redirect_uris)?;
        self.db.with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO oauth_clients (client_id, client_secret_hash, client_name, redirect_uris, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![client_id, secret_hash, client_name, uris, now],
            )?;
            Ok(())
        })?;
        Ok(RegisteredClient {
            client_id,
            client_secret: Some(client_secret),
            client_name,
            redirect_uris,
        })
    }

    pub fn get_client(&self, client_id: &str) -> Result<Option<RegisteredClient>> {
        self.db.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT client_id, client_name, redirect_uris FROM oauth_clients WHERE client_id = ?1",
                    params![client_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    },
                )
                .optional()?;
            Ok(match row {
                Some((id, name, uris)) => Some(RegisteredClient {
                    client_id: id,
                    client_secret: None,
                    client_name: name,
                    redirect_uris: serde_json::from_str(&uris).unwrap_or_default(),
                }),
                None => None,
            })
        })
    }

    pub fn validate_client_redirect(&self, client_id: &str, redirect_uri: &str) -> Result<bool> {
        let Some(client) = self.get_client(client_id)? else {
            return Ok(false);
        };
        Ok(client.redirect_uris.iter().any(|u| u == redirect_uri))
    }

    pub fn create_auth_code(
        &self,
        client_id: &str,
        redirect_uri: &str,
        scope: Option<&str>,
        code_challenge: Option<&str>,
        code_challenge_method: Option<&str>,
        username: &str,
    ) -> Result<String> {
        let code = format!("hc-{}", uuid::Uuid::new_v4());
        let expires = (Utc::now() + Duration::minutes(10)).to_rfc3339();
        self.db.with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO auth_codes
                 (code, client_id, redirect_uri, scope, code_challenge, code_challenge_method, username, expires_at, used)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
                params![
                    code,
                    client_id,
                    redirect_uri,
                    scope,
                    code_challenge,
                    code_challenge_method,
                    username,
                    expires
                ],
            )?;
            Ok(())
        })?;
        Ok(code)
    }

    pub fn exchange_code(
        &self,
        code: &str,
        client_id: &str,
        redirect_uri: &str,
        code_verifier: Option<&str>,
    ) -> Result<(String, String, u64)> {
        #[derive(Debug)]
        struct Row {
            client_id: String,
            redirect_uri: String,
            scope: Option<String>,
            challenge: Option<String>,
            method: Option<String>,
            username: String,
            expires_at: String,
            used: i64,
        }

        let row: Row = self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT client_id, redirect_uri, scope, code_challenge, code_challenge_method, username, expires_at, used
                 FROM auth_codes WHERE code = ?1",
                params![code],
                |r| {
                    Ok(Row {
                        client_id: r.get(0)?,
                        redirect_uri: r.get(1)?,
                        scope: r.get(2)?,
                        challenge: r.get(3)?,
                        method: r.get(4)?,
                        username: r.get(5)?,
                        expires_at: r.get(6)?,
                        used: r.get(7)?,
                    })
                },
            )
            .context("invalid authorization code")
        })?;

        if row.used != 0 {
            bail!("authorization code already used");
        }
        if row.client_id != client_id {
            bail!("client_id mismatch");
        }
        if row.redirect_uri != redirect_uri {
            bail!("redirect_uri mismatch");
        }
        let expires = chrono::DateTime::parse_from_rfc3339(&row.expires_at)
            .map_err(|e| anyhow::anyhow!("bad expiry: {e}"))?;
        if expires < Utc::now() {
            bail!("authorization code expired");
        }

        if let Some(challenge) = row.challenge.as_deref() {
            let verifier = code_verifier.context("code_verifier required (PKCE)")?;
            let method = row.method.as_deref().unwrap_or("S256");
            if method != "S256" {
                bail!("unsupported code_challenge_method");
            }
            let computed = pkce_s256(verifier);
            if computed != challenge {
                bail!("invalid code_verifier");
            }
        }

        self.db.with_conn_mut(|conn| {
            conn.execute(
                "UPDATE auth_codes SET used = 1 WHERE code = ?1",
                params![code],
            )?;
            Ok(())
        })?;

        self.issue_tokens(&row.client_id, &row.username, row.scope.as_deref())
    }

    pub fn refresh(
        &self,
        refresh_token: &str,
        client_id: Option<&str>,
    ) -> Result<(String, String, u64)> {
        let refresh_hash = hash_token(refresh_token);
        #[derive(Debug)]
        struct Row {
            client_id: String,
            username: String,
            scope: Option<String>,
            refresh_expires_at: String,
            revoked: i64,
        }
        let row: Row = self.db.with_conn(|conn| {
            conn.query_row(
                "SELECT client_id, username, scope, refresh_expires_at, revoked
                 FROM tokens WHERE refresh_token_hash = ?1",
                params![refresh_hash],
                |r| {
                    Ok(Row {
                        client_id: r.get(0)?,
                        username: r.get(1)?,
                        scope: r.get(2)?,
                        refresh_expires_at: r.get(3)?,
                        revoked: r.get(4)?,
                    })
                },
            )
            .context("invalid refresh token")
        })?;

        if row.revoked != 0 {
            bail!("refresh token revoked");
        }
        if let Some(cid) = client_id
            && cid != row.client_id
        {
            bail!("client_id mismatch");
        }
        let expires = chrono::DateTime::parse_from_rfc3339(&row.refresh_expires_at)
            .map_err(|e| anyhow::anyhow!("bad refresh expiry: {e}"))?;
        if expires < Utc::now() {
            bail!("refresh token expired");
        }

        self.db.with_conn_mut(|conn| {
            conn.execute(
                "UPDATE tokens SET revoked = 1 WHERE refresh_token_hash = ?1",
                params![refresh_hash],
            )?;
            Ok(())
        })?;

        self.issue_tokens(&row.client_id, &row.username, row.scope.as_deref())
    }

    pub fn validate_access_token(&self, token: &str) -> Result<Option<TokenInfo>> {
        let hash = hash_token(token);
        self.db.with_conn(|conn| {
            let row = conn
                .query_row(
                    "SELECT username, client_id, scope, access_expires_at, revoked
                     FROM tokens WHERE access_token_hash = ?1",
                    params![hash],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, i64>(4)?,
                        ))
                    },
                )
                .optional()?;
            let Some((username, client_id, scope, expires_at, revoked)) = row else {
                return Ok(None);
            };
            if revoked != 0 {
                return Ok(None);
            }
            let expires = chrono::DateTime::parse_from_rfc3339(&expires_at)
                .map_err(|e| anyhow::anyhow!("bad access expiry: {e}"))?;
            if expires < Utc::now() {
                return Ok(None);
            }
            Ok(Some(TokenInfo {
                username,
                client_id,
                scope,
            }))
        })
    }

    fn issue_tokens(
        &self,
        client_id: &str,
        username: &str,
        scope: Option<&str>,
    ) -> Result<(String, String, u64)> {
        let access = format!("at-{}", random_string(40));
        let refresh = format!("rt-{}", random_string(40));
        let access_expires_in: u64 = 24 * 3600;
        let access_exp = (Utc::now() + Duration::seconds(access_expires_in as i64)).to_rfc3339();
        let refresh_exp = (Utc::now() + Duration::days(30)).to_rfc3339();
        self.db.with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO tokens
                 (access_token_hash, refresh_token_hash, client_id, username, scope, access_expires_at, refresh_expires_at, revoked)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
                params![
                    hash_token(&access),
                    hash_token(&refresh),
                    client_id,
                    username,
                    scope,
                    access_exp,
                    refresh_exp
                ],
            )?;
            Ok(())
        })?;
        Ok((access, refresh, access_expires_in))
    }
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn pkce_s256(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

pub fn random_string(len: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    (0..len)
        .map(|_| CHARSET[rng.random_range(0..CHARSET.len())] as char)
        .collect()
}

pub fn basic_auth_decode(header: &str) -> Option<(String, String)> {
    let encoded = header.strip_prefix("Basic ")?;
    let decoded = String::from_utf8(STANDARD.decode(encoded).ok()?).ok()?;
    let (id, secret) = decoded.split_once(':')?;
    Some((id.to_string(), secret.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_is_stable() {
        let challenge = pkce_s256("verifier");
        assert_eq!(challenge, pkce_s256("verifier"));
        assert_ne!(challenge, pkce_s256("other"));
    }
}
