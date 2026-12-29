use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversionSettings {
    pub document_description: Option<String>,
    pub default_source_language: Option<String>,
    pub default_target_language: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeValue {
    Set(String),
    Clear,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_description: Option<ChangeValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_source_language: Option<ChangeValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_target_language: Option<ChangeValue>,
}

impl SettingsPatch {
    pub fn is_empty(&self) -> bool {
        self.document_description.is_none()
            && self.default_source_language.is_none()
            && self.default_target_language.is_none()
    }

    pub fn apply(&self, settings: &mut ConversionSettings) {
        if let Some(change) = &self.document_description {
            settings.document_description = apply_change(change);
        }
        if let Some(change) = &self.default_source_language {
            settings.default_source_language = apply_change(change);
        }
        if let Some(change) = &self.default_target_language {
            settings.default_target_language = apply_change(change);
        }
    }
}

fn apply_change(change: &ChangeValue) -> Option<String> {
    match change {
        ChangeValue::Set(value) => Some(value.clone()),
        ChangeValue::Clear => None,
    }
}

#[derive(Debug)]
pub enum StoreError {
    UnknownContext,
    Sql(rusqlite::Error),
    Json(serde_json::Error),
    Corrupt(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::UnknownContext => write!(f, "unknown context"),
            StoreError::Sql(e) => write!(f, "sqlite error: {e}"),
            StoreError::Json(e) => write!(f, "json error: {e}"),
            StoreError::Corrupt(msg) => write!(f, "corrupt context store: {msg}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(value: rusqlite::Error) -> Self {
        StoreError::Sql(value)
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(value: serde_json::Error) -> Self {
        StoreError::Json(value)
    }
}

pub struct Store {
    conn: Mutex<Connection>,
    cursor_secret: [u8; 32],
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             CREATE TABLE IF NOT EXISTS meta (
                 key TEXT PRIMARY KEY,
                 value BLOB NOT NULL
             );
             CREATE TABLE IF NOT EXISTS changes (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 parent_id INTEGER REFERENCES changes(id),
                 patch TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS contexts (
                 id TEXT PRIMARY KEY,
                 head_change_id INTEGER REFERENCES changes(id),
                 created_at INTEGER NOT NULL
             );",
        )?;

        let stored_secret: Option<Vec<u8>> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'cursor_secret'",
                [],
                |row| row.get(0),
            )
            .optional()?;

        let cursor_secret = match stored_secret {
            Some(bytes) if bytes.len() == 32 => {
                let mut secret = [0u8; 32];
                secret.copy_from_slice(&bytes);
                secret
            }
            _ => {
                let secret = generate_secret();
                conn.execute(
                    "INSERT INTO meta (key, value) VALUES ('cursor_secret', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![secret.as_slice()],
                )?;
                secret
            }
        };

        Ok(Self {
            conn: Mutex::new(conn),
            cursor_secret,
        })
    }

    pub fn cursor_secret(&self) -> [u8; 32] {
        self.cursor_secret
    }

    pub fn settings_for_context(&self, context_id: &str) -> Result<ConversionSettings, StoreError> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        load_settings(&conn, context_id)?.ok_or(StoreError::UnknownContext)
    }

    pub fn create_context(
        &self,
        parent_context_id: Option<&str>,
        patch: SettingsPatch,
    ) -> Result<String, StoreError> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction()?;

        let parent_head: Option<i64> = match parent_context_id {
            Some(parent) => {
                let head: Option<Option<i64>> = tx
                    .query_row(
                        "SELECT head_change_id FROM contexts WHERE id = ?1",
                        params![parent],
                        |row| row.get(0),
                    )
                    .optional()?;
                match head {
                    Some(head) => head,
                    None => return Err(StoreError::UnknownContext),
                }
            }
            None => None,
        };

        let head_change_id = if patch.is_empty() {
            parent_head
        } else {
            let patch_json = serde_json::to_string(&patch)?;
            tx.execute(
                "INSERT INTO changes (parent_id, patch) VALUES (?1, ?2)",
                params![parent_head, patch_json],
            )?;
            Some(tx.last_insert_rowid())
        };

        let context_id = Uuid::now_v7().to_string();
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        tx.execute(
            "INSERT INTO contexts (id, head_change_id, created_at) VALUES (?1, ?2, ?3)",
            params![context_id, head_change_id, created_at],
        )?;
        tx.commit()?;
        Ok(context_id)
    }

    pub fn set_document_description(
        &self,
        context_id: &str,
        change: ChangeValue,
    ) -> Result<(), StoreError> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction()?;
        let head: Option<Option<i64>> = tx
            .query_row(
                "SELECT head_change_id FROM contexts WHERE id = ?1",
                params![context_id],
                |row| row.get(0),
            )
            .optional()?;
        let head = match head {
            Some(head) => head,
            None => return Err(StoreError::UnknownContext),
        };

        let patch = SettingsPatch {
            document_description: Some(change),
            ..SettingsPatch::default()
        };
        let patch_json = serde_json::to_string(&patch)?;
        tx.execute(
            "INSERT INTO changes (parent_id, patch) VALUES (?1, ?2)",
            params![head, patch_json],
        )?;
        let new_head = tx.last_insert_rowid();
        tx.execute(
            "UPDATE contexts SET head_change_id = ?1 WHERE id = ?2",
            params![new_head, context_id],
        )?;
        tx.commit()?;
        Ok(())
    }
}

fn load_settings(
    conn: &Connection,
    context_id: &str,
) -> Result<Option<ConversionSettings>, StoreError> {
    let head: Option<Option<i64>> = conn
        .query_row(
            "SELECT head_change_id FROM contexts WHERE id = ?1",
            params![context_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(mut current) = head else {
        return Ok(None);
    };

    let mut patches = Vec::new();
    while let Some(change_id) = current {
        let row: Option<(Option<i64>, String)> = conn
            .query_row(
                "SELECT parent_id, patch FROM changes WHERE id = ?1",
                params![change_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((parent_id, patch_json)) = row else {
            return Err(StoreError::Corrupt(format!("missing change {change_id}")));
        };
        let patch: SettingsPatch = serde_json::from_str(&patch_json)?;
        patches.push(patch);
        current = parent_id;
        if patches.len() > 1_000_000 {
            return Err(StoreError::Corrupt("change chain too long".into()));
        }
    }

    let mut settings = ConversionSettings::default();
    for patch in patches.iter().rev() {
        patch.apply(&mut settings);
    }
    Ok(Some(settings))
}

fn generate_secret() -> [u8; 32] {
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let mut secret = [0u8; 32];
    secret[..16].copy_from_slice(a.as_bytes());
    secret[16..].copy_from_slice(b.as_bytes());
    secret
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn open_temp() -> (tempfile::TempDir, Store) {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("riqi.db")).unwrap();
        (dir, store)
    }

    #[test]
    fn scratch_context_has_empty_settings() {
        let (_dir, store) = open_temp();
        let id = store
            .create_context(None, SettingsPatch::default())
            .unwrap();
        assert_eq!(
            store.settings_for_context(&id).unwrap(),
            ConversionSettings::default()
        );
    }

    #[test]
    fn init_patch_sets_settings_and_fork_inherits() {
        let (_dir, store) = open_temp();
        let parent = store
            .create_context(
                None,
                SettingsPatch {
                    document_description: Some(ChangeValue::Set("topic".into())),
                    default_source_language: Some(ChangeValue::Set("ja-Hira".into())),
                    default_target_language: Some(ChangeValue::Set("ja".into())),
                },
            )
            .unwrap();
        let child = store
            .create_context(Some(&parent), SettingsPatch::default())
            .unwrap();
        let child_settings = store.settings_for_context(&child).unwrap();
        assert_eq!(
            child_settings.document_description.as_deref(),
            Some("topic")
        );
        assert_eq!(
            child_settings.default_source_language.as_deref(),
            Some("ja-Hira")
        );
        assert_eq!(
            child_settings.default_target_language.as_deref(),
            Some("ja")
        );
    }

    #[test]
    fn set_description_updates_same_context_and_does_not_affect_existing_fork() {
        let (_dir, store) = open_temp();
        let parent = store
            .create_context(None, SettingsPatch::default())
            .unwrap();
        let child = store
            .create_context(Some(&parent), SettingsPatch::default())
            .unwrap();

        store
            .set_document_description(&parent, ChangeValue::Set("new".into()))
            .unwrap();
        assert_eq!(
            store
                .settings_for_context(&parent)
                .unwrap()
                .document_description
                .as_deref(),
            Some("new")
        );
        assert_eq!(
            store
                .settings_for_context(&child)
                .unwrap()
                .document_description,
            None
        );

        let fresh_fork = store
            .create_context(Some(&parent), SettingsPatch::default())
            .unwrap();
        assert_eq!(
            store
                .settings_for_context(&fresh_fork)
                .unwrap()
                .document_description
                .as_deref(),
            Some("new")
        );
    }

    #[test]
    fn clear_patch_removes_inherited_setting() {
        let (_dir, store) = open_temp();
        let parent = store
            .create_context(
                None,
                SettingsPatch {
                    document_description: Some(ChangeValue::Set("topic".into())),
                    ..SettingsPatch::default()
                },
            )
            .unwrap();
        let child = store
            .create_context(
                Some(&parent),
                SettingsPatch {
                    document_description: Some(ChangeValue::Clear),
                    ..SettingsPatch::default()
                },
            )
            .unwrap();
        assert_eq!(
            store
                .settings_for_context(&child)
                .unwrap()
                .document_description,
            None
        );
    }

    #[test]
    fn unknown_parent_is_rejected() {
        let (_dir, store) = open_temp();
        let err = store
            .create_context(Some("missing"), SettingsPatch::default())
            .unwrap_err();
        assert!(matches!(err, StoreError::UnknownContext));
    }
}
