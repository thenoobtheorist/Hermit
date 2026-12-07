use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Key, Nonce,
};
use chrono::Utc;
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};

use crate::error::HermitError;
use crate::identity::DeviceIdentity;
use crate::storage::{ChannelInfo, ChatMessage, LocalStore, SavedRoom};

const MAGIC_HEADER: &[u8; 8] = b"HERMIT1\0";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPayload {
    pub version: u32,
    pub exported_at_ms: i64,
    pub identity: DeviceIdentity,
    pub saved_rooms: Vec<SavedRoom>,
    pub saved_channels: Vec<ChannelInfo>,
    pub messages: Vec<ChatMessage>,
}

fn derive_backup_key(password: &str, salt: &[u8; SALT_LEN]) -> Result<[u8; 32], HermitError> {
    if password.is_empty() {
        return Err(HermitError::Backup {
            message: "Backup password cannot be empty".into(),
        });
    }
    let params = Params::default();
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out_key = [0u8; 32];
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut out_key)
        .map_err(|e| HermitError::Backup {
            message: format!("Argon2id key derivation failed: {e}"),
        })?;
    Ok(out_key)
}

/// Encrypt a `BackupPayload` into a portable `.hermit` archive using Argon2id + ChaCha20-Poly1305.
pub fn encrypt_backup_payload(
    password: &str,
    payload: &BackupPayload,
) -> Result<Vec<u8>, HermitError> {
    let json = serde_json::to_vec(payload)?;

    let mut salt = [0u8; SALT_LEN];
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce_bytes);

    let key = derive_backup_key(password, &salt)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), json.as_slice())
        .map_err(|e| HermitError::Backup {
            message: format!("Backup encryption failed: {e}"),
        })?;

    let mut archive = Vec::with_capacity(MAGIC_HEADER.len() + SALT_LEN + NONCE_LEN + ciphertext.len());
    archive.extend_from_slice(MAGIC_HEADER);
    archive.extend_from_slice(&salt);
    archive.extend_from_slice(&nonce_bytes);
    archive.extend_from_slice(&ciphertext);
    Ok(archive)
}

/// Decrypt a `.hermit` archive back into a `BackupPayload`.
pub fn decrypt_backup_payload(
    password: &str,
    archive_bytes: &[u8],
) -> Result<BackupPayload, HermitError> {
    let min_len = MAGIC_HEADER.len() + SALT_LEN + NONCE_LEN + 16;
    if archive_bytes.len() < min_len {
        return Err(HermitError::Backup {
            message: "Archive is truncated or not a valid .hermit file".into(),
        });
    }
    if &archive_bytes[..8] != MAGIC_HEADER {
        return Err(HermitError::Backup {
            message: "Invalid .hermit magic header".into(),
        });
    }

    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&archive_bytes[8..24]);

    let mut nonce_bytes = [0u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(&archive_bytes[24..36]);

    let ciphertext = &archive_bytes[36..];
    let key = derive_backup_key(password, &salt)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));

    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext)
        .map_err(|_| HermitError::Backup {
            message: "Incorrect password or corrupted .hermit archive".into(),
        })?;

    let payload: BackupPayload = serde_json::from_slice(&plaintext).map_err(|e| HermitError::Backup {
        message: format!("Corrupted backup JSON payload: {e}"),
    })?;
    Ok(payload)
}

/// Export the current device identity, rooms, channels, and local SQLite history into a `.hermit` archive.
pub fn export_from_store(
    store: &LocalStore,
    identity: &DeviceIdentity,
    password: &str,
) -> Result<Vec<u8>, HermitError> {
    let payload = BackupPayload {
        version: 1,
        exported_at_ms: Utc::now().timestamp_millis(),
        identity: identity.clone(),
        saved_rooms: store.list_saved_rooms()?,
        saved_channels: store.list_all_channels()?,
        messages: store.load_all_messages_for_backup()?,
    };
    encrypt_backup_payload(password, &payload)
}

/// Restore a `.hermit` archive into a `LocalStore` and return the restored `DeviceIdentity`.
pub fn restore_into_store(
    store: &LocalStore,
    archive_bytes: &[u8],
    password: &str,
) -> Result<DeviceIdentity, HermitError> {
    let payload = decrypt_backup_payload(password, archive_bytes)?;
    store.save_identity(&payload.identity)?;
    for room in &payload.saved_rooms {
        store.save_room(room)?;
    }
    for ch in &payload.saved_channels {
        store.save_channel(ch, None)?;
    }
    for msg in &payload.messages {
        store.save_message(msg)?;
    }
    Ok(payload.identity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{generate_identity, UserBadge};

    #[test]
    fn backup_export_and_restore_roundtrip() {
        let store1 = LocalStore::open_in_memory().unwrap();
        let identity = generate_identity("standuser".into()).unwrap();
        store1.save_identity(&identity).unwrap();

        let room = SavedRoom {
            room_id: "11111111-1111-1111-1111-111111111111".into(),
            name: "Morioh".into(),
            invite_uri: "hermit://join?room=11111111-1111-1111-1111-111111111111&key=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into(),
            master_key_b64: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into(),
            disable_fun_commands: false,
            created_at_ms: 1700000000000,
        };
        store1.save_room(&room).unwrap();

        let channel = ChannelInfo {
            channel_id: "22222222-2222-2222-2222-222222222222".into(),
            room_id: Some(room.room_id.clone()),
            name: "general".into(),
            kind: crate::storage::ChannelKind::Text,
            peer_handle: None,
        };
        store1.save_channel(&channel, None).unwrap();

        let msg = ChatMessage {
            id: "msg-1".into(),
            channel_id: channel.channel_id.clone(),
            sender_pubkey: identity.public_key_hex.clone(),
            sender_handle: identity.handle.clone(),
            sender_badge: UserBadge::None,
            content: "Offline SQLite history survives 30-day server purge".into(),
            created_at_ms: 1700000001000,
            display_timestamp: None,
            era_badge: None,
            erased: false,
        };
        store1.save_message(&msg).unwrap();

        let archive = export_from_store(&store1, &identity, "correct-horse-battery-staple").unwrap();
        assert!(archive.starts_with(b"HERMIT1\0"));

        // Wrong password fails cleanly
        let store_fail = LocalStore::open_in_memory().unwrap();
        assert!(restore_into_store(&store_fail, &archive, "wrong-password").is_err());

        // Correct password restores identity, rooms, channels, and history
        let store2 = LocalStore::open_in_memory().unwrap();
        let restored_id =
            restore_into_store(&store2, &archive, "correct-horse-battery-staple").unwrap();
        assert_eq!(restored_id, identity);
        assert_eq!(store2.list_saved_rooms().unwrap(), vec![room]);
        assert_eq!(store2.list_all_channels().unwrap(), vec![channel]);
        assert_eq!(store2.load_messages("22222222-2222-2222-2222-222222222222", 10).unwrap(), vec![msg]);
    }
}
