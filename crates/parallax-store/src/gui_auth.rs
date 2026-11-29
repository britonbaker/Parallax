//! Local admin authentication and session storage for the built-in web GUI
//! (docs/adr/0019-web-gui.md).
//!
//! Passwords are stored as Argon2id PHC strings in `gui_users`. Session
//! cookies hold 32 random bytes (hex-encoded); only their SHA-256 digest is
//! kept in `gui_sessions`, which backup snapshots skip and restores clear.

use std::path::PathBuf;

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use parallax_core::secret::Secret;
use rand::Rng;
use sha2::{Digest, Sha256};

use crate::{Error, Result, Store, BUSY_TIMEOUT};

/// The single local admin username used in M3.
pub const ADMIN_USER: &str = "admin";
/// Minimum accepted password length.
pub const MIN_PASSWORD_LEN: usize = 8;
/// Default session lifetime (7 days, in seconds).
pub const SESSION_TTL_SECS: i64 = 7 * 24 * 60 * 60;

/// Handle to the `gui_users` and `gui_sessions` tables of an open database.
///
/// Cheap to clone and safe to use from the GUI's async handlers without
/// routing auth reads and writes through the daemon's apply engine.
#[derive(Clone)]
pub struct GuiAuthStore {
    path: PathBuf,
    db: turso::Database,
}

impl std::fmt::Debug for GuiAuthStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuiAuthStore")
            .field("path", &self.path)
            .finish()
    }
}

impl Store {
    /// A handle for reading and updating GUI admin credentials and sessions on
    /// this open database.
    pub fn gui_auth(&self) -> GuiAuthStore {
        GuiAuthStore {
            path: self.path.clone(),
            db: self.db.clone(),
        }
    }
}

/// Hash `password` with Argon2id and a fresh 16-byte random salt.
///
/// CPU-intensive by design; call from `spawn_blocking` inside async servers.
pub fn hash_password(password: &Secret) -> Result<String> {
    let raw = password.expose();
    if raw.chars().count() < MIN_PASSWORD_LEN {
        return Err(Error::Invalid(format!(
            "GUI admin password must be at least {MIN_PASSWORD_LEN} characters"
        )));
    }
    let mut salt_bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut salt_bytes);
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|e| Error::Invalid(format!("encoding password salt: {e}")))?;
    Argon2::default()
        .hash_password(raw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| Error::Invalid(format!("hashing GUI password: {e}")))
}

/// Verify `password` against an Argon2id PHC string in constant time.
pub fn verify_password(password: &Secret, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.expose().as_bytes(), &parsed)
        .is_ok()
}

fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    hex_encode(&digest)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn new_session_token() -> Secret {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    Secret::new(hex_encode(&bytes))
}

impl GuiAuthStore {
    async fn connect(&self) -> Result<turso::Connection> {
        let conn = self.db.connect()?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.execute("PRAGMA foreign_keys = ON", ()).await?;
        Ok(conn)
    }

    /// True once at least one admin user exists.
    pub async fn has_admin(&self) -> Result<bool> {
        let conn = self.connect().await?;
        let mut rows = conn.query("SELECT COUNT(*) FROM gui_users", ()).await?;
        let count = match rows.next().await? {
            Some(row) => row.get::<i64>(0)?,
            None => 0,
        };
        Ok(count > 0)
    }

    /// Create the initial admin account if none exists yet. Returns `true` if
    /// created, `false` if an admin already existed (nothing changed).
    pub async fn setup_admin_if_empty(&self, password_hash: &str, now_secs: i64) -> Result<bool> {
        let conn = self.connect().await?;
        conn.execute("BEGIN IMMEDIATE", ()).await?;
        let res = async {
            let mut rows = conn.query("SELECT COUNT(*) FROM gui_users", ()).await?;
            let count = match rows.next().await? {
                Some(row) => row.get::<i64>(0)?,
                None => 0,
            };
            drop(rows);
            if count > 0 {
                return Ok(false);
            }
            conn.execute(
                "INSERT INTO gui_users (username, password_hash, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)",
                (ADMIN_USER, password_hash, now_secs),
            )
            .await?;
            Ok(true)
        }
        .await;
        finish_tx(&conn, res).await
    }

    /// Set or replace the local admin password and revoke every active session.
    pub async fn set_admin_password(&self, password_hash: &str, now_secs: i64) -> Result<()> {
        let conn = self.connect().await?;
        conn.execute("BEGIN IMMEDIATE", ()).await?;
        let res = async {
            let mut rows = conn
                .query(
                    "SELECT id FROM gui_users WHERE username = ?1",
                    (ADMIN_USER,),
                )
                .await?;
            let existing = rows.next().await?.map(|r| r.get::<i64>(0)).transpose()?;
            drop(rows);
            match existing {
                Some(id) => {
                    conn.execute(
                        "UPDATE gui_users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3",
                        (password_hash, now_secs, id),
                    )
                    .await?;
                }
                None => {
                    conn.execute(
                        "INSERT INTO gui_users (username, password_hash, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?3)",
                        (ADMIN_USER, password_hash, now_secs),
                    )
                    .await?;
                }
            }
            conn.execute("DELETE FROM gui_sessions", ()).await?;
            Ok(())
        }
        .await;
        finish_tx(&conn, res).await
    }

    /// Look up `(user_id, password_hash)` for `username`.
    pub async fn user_credentials(&self, username: &str) -> Result<Option<(i64, String)>> {
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                "SELECT id, password_hash FROM gui_users WHERE username = ?1",
                (username,),
            )
            .await?;
        match rows.next().await? {
            Some(row) => Ok(Some((row.get::<i64>(0)?, row.get::<String>(1)?))),
            None => Ok(None),
        }
    }

    /// Mint a new session token for `user_id`, pruning expired sessions.
    pub async fn create_session(
        &self,
        user_id: i64,
        now_secs: i64,
        ttl_secs: i64,
    ) -> Result<Secret> {
        let token = new_session_token();
        let digest = sha256_hex(token.expose());
        let expires = now_secs.saturating_add(ttl_secs);
        let conn = self.connect().await?;
        conn.execute("BEGIN IMMEDIATE", ()).await?;
        let res = async {
            conn.execute(
                "DELETE FROM gui_sessions WHERE expires_at <= ?1",
                (now_secs,),
            )
            .await?;
            conn.execute(
                "INSERT INTO gui_sessions (token_hash, user_id, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4)",
                (digest.as_str(), user_id, now_secs, expires),
            )
            .await?;
            Ok(())
        }
        .await;
        finish_tx(&conn, res).await?;
        Ok(token)
    }

    /// Return the username if `token` matches an unexpired session.
    pub async fn validate_session(&self, token: &str, now_secs: i64) -> Result<Option<String>> {
        if token.is_empty() {
            return Ok(None);
        }
        let digest = sha256_hex(token);
        let conn = self.connect().await?;
        let mut rows = conn
            .query(
                "SELECT u.username
                 FROM gui_sessions s
                 JOIN gui_users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2",
                (digest.as_str(), now_secs),
            )
            .await?;
        match rows.next().await? {
            Some(row) => Ok(Some(row.get::<String>(0)?)),
            None => Ok(None),
        }
    }

    /// Revoke one session token (logout).
    pub async fn delete_session(&self, token: &str) -> Result<()> {
        if token.is_empty() {
            return Ok(());
        }
        let digest = sha256_hex(token);
        let conn = self.connect().await?;
        conn.execute(
            "DELETE FROM gui_sessions WHERE token_hash = ?1",
            (digest.as_str(),),
        )
        .await?;
        Ok(())
    }
}

async fn finish_tx<T>(conn: &turso::Connection, result: Result<T>) -> Result<T> {
    match result {
        Ok(val) => {
            conn.execute("COMMIT", ()).await?;
            Ok(val)
        }
        Err(e) => {
            let _ = conn.execute("ROLLBACK", ()).await;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TempDir;
    use parallax_core::testing::canonical_config;

    #[tokio::test]
    async fn admin_setup_login_sessions_and_backup_restore_clear_sessions() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "parallax-gui-auth").unwrap();
        let db_path = dir.path().join("parallax.db");
        let key_path = dir.path().join("wg.key");
        std::fs::write(
            &key_path,
            format!(
                "{}\n",
                parallax_core::testing::keypair(200).private.expose_base64()
            ),
        )
        .unwrap();

        let mut store = Store::create(&db_path).await.unwrap();
        let cfg = canonical_config();
        store.save(&cfg).await.unwrap();

        let auth = store.gui_auth();
        assert!(!auth.has_admin().await.unwrap());

        // Short password refused.
        assert!(hash_password(&Secret::new("short")).is_err());

        let pw = Secret::new("correct-horse-battery");
        let hash = hash_password(&pw).unwrap();
        assert!(verify_password(&pw, &hash));
        assert!(!verify_password(&Secret::new("wrong-password"), &hash));

        // First-run setup succeeds once, second is a no-op.
        assert!(auth.setup_admin_if_empty(&hash, 1_000).await.unwrap());
        assert!(!auth.setup_admin_if_empty(&hash, 1_001).await.unwrap());
        assert!(auth.has_admin().await.unwrap());

        let (uid, stored_hash) = auth.user_credentials(ADMIN_USER).await.unwrap().unwrap();
        assert!(verify_password(&pw, &stored_hash));

        // Create and validate session, check expiry and logout.
        let tok = auth.create_session(uid, 1_000, 3_600).await.unwrap();
        assert_eq!(
            auth.validate_session(tok.expose(), 2_000)
                .await
                .unwrap()
                .as_deref(),
            Some(ADMIN_USER)
        );
        assert_eq!(
            auth.validate_session(tok.expose(), 5_000).await.unwrap(),
            None
        );

        // Snapshot taken while a session is active must NOT change checksum when
        // another session is created, and restoring it must clear live sessions
        // while preserving the admin account.
        let snap1 = store.snapshot(&key_path).await.unwrap();
        let tok2 = auth.create_session(uid, 2_000, 3_600).await.unwrap();
        let snap2 = store.snapshot(&key_path).await.unwrap();
        assert_eq!(snap1.contents_sha256(), snap2.contents_sha256());

        let (backup_file, _) =
            crate::backup::write(&snap1, dir.path(), None, std::time::UNIX_EPOCH).unwrap();
        let opened = crate::backup::open(&backup_file, None).unwrap();
        let stage_dir = TempDir::new_in(dir.path(), "stage").unwrap();
        let staged = opened.stage(stage_dir.path()).await.unwrap();
        store.replace_with(&staged, Some(&cfg)).await.unwrap();

        // Active session cleared by restore, admin user preserved.
        assert!(auth.has_admin().await.unwrap());
        assert_eq!(
            auth.validate_session(tok2.expose(), 2_500).await.unwrap(),
            None
        );

        // Password reset clears sessions too.
        let tok3 = auth.create_session(uid, 3_000, 3_600).await.unwrap();
        let new_hash = hash_password(&Secret::new("another-strong-pass")).unwrap();
        auth.set_admin_password(&new_hash, 3_100).await.unwrap();
        assert_eq!(
            auth.validate_session(tok3.expose(), 3_200).await.unwrap(),
            None
        );
    }
}
