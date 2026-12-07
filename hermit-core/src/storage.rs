use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::HermitError;
use crate::identity::{DeviceIdentity, UserBadge};

const THIRTY_DAYS_MS: i64 = 30 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum RetentionPolicy {
    Forever,
    Days30,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum ChannelKind {
    Text,
    Voice,
    Dm,
}

impl ChannelKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ChannelKind::Text => "text",
            ChannelKind::Voice => "voice",
            ChannelKind::Dm => "dm",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "voice" => ChannelKind::Voice,
            "dm" => ChannelKind::Dm,
            _ => ChannelKind::Text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct SavedRoom {
    pub room_id: String,
    pub name: String,
    pub invite_uri: String,
    pub master_key_b64: String,
    pub disable_fun_commands: bool,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct ChannelInfo {
    pub channel_id: String,
    pub room_id: Option<String>,
    pub name: String,
    pub kind: ChannelKind,
    pub peer_handle: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct ChatMessage {
    pub id: String,
    pub channel_id: String,
    pub sender_pubkey: String,
    pub sender_handle: String,
    pub sender_badge: UserBadge,
    pub content: String,
    pub created_at_ms: i64,
    pub display_timestamp: Option<String>,
    pub era_badge: Option<String>,
    pub erased: bool,
}

#[derive(Clone)]
pub struct LocalStore {
    conn: Arc<Mutex<Connection>>,
}

impl LocalStore {
    pub fn open(path: &str) -> Result<Self, HermitError> {
        if let Some(parent) = std::path::Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| HermitError::Storage {
                    message: format!("Failed to create SQLite directory: {e}"),
                })?;
            }
        }
        let conn = Connection::open(path)?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, HermitError> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, HermitError> {
        self.conn.lock().map_err(|_| HermitError::Storage {
            message: "SQLite mutex poisoned".into(),
        })
    }

    fn init_schema(&self) -> Result<(), HermitError> {
        let conn = self.lock()?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS saved_rooms (
                room_id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                invite_uri TEXT NOT NULL,
                master_key_b64 TEXT NOT NULL,
                disable_fun_commands INTEGER NOT NULL DEFAULT 0,
                created_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS saved_channels (
                channel_id TEXT PRIMARY KEY,
                room_id TEXT,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                peer_handle TEXT,
                dm_key_b64 TEXT
            );

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                channel_id TEXT NOT NULL,
                sender_pubkey TEXT NOT NULL,
                sender_handle TEXT NOT NULL,
                sender_badge TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at_ms INTEGER NOT NULL,
                display_timestamp TEXT,
                era_badge TEXT,
                erased INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_local_messages_channel
                ON messages (channel_id, created_at_ms ASC);
            "#,
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, HermitError> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), HermitError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn save_identity(&self, identity: &DeviceIdentity) -> Result<(), HermitError> {
        let json = serde_json::to_string(identity)?;
        self.set_setting("device_identity", &json)
    }

    pub fn load_identity(&self) -> Result<Option<DeviceIdentity>, HermitError> {
        match self.get_setting("device_identity")? {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    pub fn get_retention_policy(&self) -> Result<RetentionPolicy, HermitError> {
        match self.get_setting("retention_policy")?.as_deref() {
            Some("Days30") => Ok(RetentionPolicy::Days30),
            Some("Off") => Ok(RetentionPolicy::Off),
            _ => Ok(RetentionPolicy::Forever),
        }
    }

    pub fn set_retention_policy(&self, policy: RetentionPolicy) -> Result<(), HermitError> {
        let val = match policy {
            RetentionPolicy::Forever => "Forever",
            RetentionPolicy::Days30 => "Days30",
            RetentionPolicy::Off => "Off",
        };
        self.set_setting("retention_policy", val)?;
        match policy {
            RetentionPolicy::Off => self.wipe_all_messages()?,
            RetentionPolicy::Days30 => self.prune_messages_older_than_30_days()?,
            RetentionPolicy::Forever => {}
        }
        Ok(())
    }

    pub fn prune_messages_older_than_30_days(&self) -> Result<(), HermitError> {
        let cutoff = Utc::now().timestamp_millis() - THIRTY_DAYS_MS;
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM messages WHERE created_at_ms < ?1",
            params![cutoff],
        )?;
        Ok(())
    }

    pub fn wipe_all_messages(&self) -> Result<(), HermitError> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM messages", [])?;
        Ok(())
    }

    pub fn save_room(&self, room: &SavedRoom) -> Result<(), HermitError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO saved_rooms (room_id, name, invite_uri, master_key_b64, disable_fun_commands, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(room_id) DO UPDATE SET
               name = excluded.name,
               invite_uri = excluded.invite_uri,
               master_key_b64 = excluded.master_key_b64,
               disable_fun_commands = excluded.disable_fun_commands",
            params![
                room.room_id,
                room.name,
                room.invite_uri,
                room.master_key_b64,
                if room.disable_fun_commands { 1 } else { 0 },
                room.created_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_saved_rooms(&self) -> Result<Vec<SavedRoom>, HermitError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT room_id, name, invite_uri, master_key_b64, disable_fun_commands, created_at_ms
             FROM saved_rooms ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SavedRoom {
                room_id: row.get(0)?,
                name: row.get(1)?,
                invite_uri: row.get(2)?,
                master_key_b64: row.get(3)?,
                disable_fun_commands: row.get::<_, i64>(4)? != 0,
                created_at_ms: row.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_room(&self, room_id: &str) -> Result<Option<SavedRoom>, HermitError> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT room_id, name, invite_uri, master_key_b64, disable_fun_commands, created_at_ms
             FROM saved_rooms WHERE room_id = ?1",
            params![room_id],
            |row| {
                Ok(SavedRoom {
                    room_id: row.get(0)?,
                    name: row.get(1)?,
                    invite_uri: row.get(2)?,
                    master_key_b64: row.get(3)?,
                    disable_fun_commands: row.get::<_, i64>(4)? != 0,
                    created_at_ms: row.get(5)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn save_channel(
        &self,
        channel: &ChannelInfo,
        dm_key_b64: Option<&str>,
    ) -> Result<(), HermitError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO saved_channels (channel_id, room_id, name, kind, peer_handle, dm_key_b64)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(channel_id) DO UPDATE SET
               room_id = excluded.room_id,
               name = excluded.name,
               kind = excluded.kind,
               peer_handle = excluded.peer_handle,
               dm_key_b64 = COALESCE(excluded.dm_key_b64, saved_channels.dm_key_b64)",
            params![
                channel.channel_id,
                channel.room_id,
                channel.name,
                channel.kind.as_str(),
                channel.peer_handle,
                dm_key_b64
            ],
        )?;
        Ok(())
    }

    pub fn list_channels_for_room(&self, room_id: &str) -> Result<Vec<ChannelInfo>, HermitError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT channel_id, room_id, name, kind, peer_handle
             FROM saved_channels WHERE room_id = ?1",
        )?;
        let rows = stmt.query_map(params![room_id], |row| {
            let kind_str: String = row.get(3)?;
            Ok(ChannelInfo {
                channel_id: row.get(0)?,
                room_id: row.get(1)?,
                name: row.get(2)?,
                kind: ChannelKind::from_db(&kind_str),
                peer_handle: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_all_channels(&self) -> Result<Vec<ChannelInfo>, HermitError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT channel_id, room_id, name, kind, peer_handle FROM saved_channels",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind_str: String = row.get(3)?;
            Ok(ChannelInfo {
                channel_id: row.get(0)?,
                room_id: row.get(1)?,
                name: row.get(2)?,
                kind: ChannelKind::from_db(&kind_str),
                peer_handle: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_channel_master_key(&self, channel_id: &str) -> Result<Option<String>, HermitError> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT COALESCE(sc.dm_key_b64, sr.master_key_b64)
             FROM saved_channels sc
             LEFT JOIN saved_rooms sr ON sc.room_id = sr.room_id
             WHERE sc.channel_id = ?1",
            params![channel_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn save_message(&self, msg: &ChatMessage) -> Result<(), HermitError> {
        let policy = self.get_retention_policy()?;
        if policy == RetentionPolicy::Off {
            return Ok(());
        }
        if policy == RetentionPolicy::Days30 {
            let cutoff = Utc::now().timestamp_millis() - THIRTY_DAYS_MS;
            if msg.created_at_ms < cutoff {
                return Ok(());
            }
            self.prune_messages_older_than_30_days()?;
        }

        let badge_str = serde_json::to_string(&msg.sender_badge)?;
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO messages
                (id, channel_id, sender_pubkey, sender_handle, sender_badge, content, created_at_ms, display_timestamp, era_badge, erased)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                content = excluded.content,
                display_timestamp = excluded.display_timestamp,
                era_badge = excluded.era_badge,
                erased = excluded.erased",
            params![
                msg.id,
                msg.channel_id,
                msg.sender_pubkey,
                msg.sender_handle,
                badge_str,
                msg.content,
                msg.created_at_ms,
                msg.display_timestamp,
                msg.era_badge,
                if msg.erased { 1 } else { 0 }
            ],
        )?;
        Ok(())
    }

    pub fn load_messages(
        &self,
        channel_id: &str,
        limit: u32,
    ) -> Result<Vec<ChatMessage>, HermitError> {
        let policy = self.get_retention_policy()?;
        if policy == RetentionPolicy::Off {
            return Ok(Vec::new());
        }
        if policy == RetentionPolicy::Days30 {
            self.prune_messages_older_than_30_days()?;
        }

        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, channel_id, sender_pubkey, sender_handle, sender_badge, content,
                    created_at_ms, display_timestamp, era_badge, erased
             FROM (
                 SELECT * FROM messages
                 WHERE channel_id = ?1 AND erased = 0
                 ORDER BY created_at_ms DESC
                 LIMIT ?2
             ) sub
             ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map(params![channel_id, limit as i64], |row| {
            let badge_json: String = row.get(4)?;
            let badge: UserBadge = serde_json::from_str(&badge_json).unwrap_or(UserBadge::None);
            Ok(ChatMessage {
                id: row.get(0)?,
                channel_id: row.get(1)?,
                sender_pubkey: row.get(2)?,
                sender_handle: row.get(3)?,
                sender_badge: badge,
                content: row.get(5)?,
                created_at_ms: row.get(6)?,
                display_timestamp: row.get(7)?,
                era_badge: row.get(8)?,
                erased: row.get::<_, i64>(9)? != 0,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn load_all_messages_for_backup(&self) -> Result<Vec<ChatMessage>, HermitError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, channel_id, sender_pubkey, sender_handle, sender_badge, content,
                    created_at_ms, display_timestamp, era_badge, erased
             FROM messages
             ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let badge_json: String = row.get(4)?;
            let badge: UserBadge = serde_json::from_str(&badge_json).unwrap_or(UserBadge::None);
            Ok(ChatMessage {
                id: row.get(0)?,
                channel_id: row.get(1)?,
                sender_pubkey: row.get(2)?,
                sender_handle: row.get(3)?,
                sender_badge: badge,
                content: row.get(5)?,
                created_at_ms: row.get(6)?,
                display_timestamp: row.get(7)?,
                era_badge: row.get(8)?,
                erased: row.get::<_, i64>(9)? != 0,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Used by `/king-crimson` and `/purge` to erase the last `count` messages from a channel.
    pub fn mark_last_n_erased(
        &self,
        channel_id: &str,
        count: u32,
    ) -> Result<Vec<String>, HermitError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id FROM messages
             WHERE channel_id = ?1 AND erased = 0
             ORDER BY created_at_ms DESC
             LIMIT ?2",
        )?;
        let ids: Vec<String> = stmt
            .query_map(params![channel_id, count as i64], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;

        for id in &ids {
            conn.execute("UPDATE messages SET erased = 1 WHERE id = ?1", params![id])?;
        }
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_msg(id: &str, age_days: i64) -> ChatMessage {
        let ts = Utc::now().timestamp_millis() - age_days * 24 * 60 * 60 * 1000;
        ChatMessage {
            id: id.into(),
            channel_id: "ch-1".into(),
            sender_pubkey: "abcd".into(),
            sender_handle: "alice#1234".into(),
            sender_badge: UserBadge::None,
            content: format!("hello {id}"),
            created_at_ms: ts,
            display_timestamp: None,
            era_badge: None,
            erased: false,
        }
    }

    #[test]
    fn retention_policies_behave_correctly() {
        let store = LocalStore::open_in_memory().unwrap();
        assert_eq!(store.get_retention_policy().unwrap(), RetentionPolicy::Forever);

        store.save_message(&sample_msg("old", 45)).unwrap();
        store.save_message(&sample_msg("recent", 2)).unwrap();
        assert_eq!(store.load_messages("ch-1", 50).unwrap().len(), 2);

        store.set_retention_policy(RetentionPolicy::Days30).unwrap();
        let remaining = store.load_messages("ch-1", 50).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "recent");

        store.set_retention_policy(RetentionPolicy::Off).unwrap();
        assert!(store.load_messages("ch-1", 50).unwrap().is_empty());
        store.save_message(&sample_msg("new_while_off", 0)).unwrap();
        assert!(store.load_messages("ch-1", 50).unwrap().is_empty());
    }
}
