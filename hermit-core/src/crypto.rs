use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Key, Nonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::error::HermitError;

/// Maximum ciphertext bytes allowed by Supabase RLS (`octet_length(ciphertext) <= 8192`).
pub const MAX_CIPHERTEXT_BYTES: usize = 8192;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct InviteLink {
    pub room_id: String,
    pub master_key_b64: String,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct EncryptedPacket {
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

/// Generate a fresh random 32-byte room master key.
pub fn generate_room_master_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    key
}

/// Encode a 32-byte master key as unpadded base64url.
pub fn encode_master_key(key: &[u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(key)
}

/// Decode a base64url-encoded 32-byte master key.
pub fn decode_master_key(master_key_b64: &str) -> Result<[u8; 32], HermitError> {
    let decoded = URL_SAFE_NO_PAD
        .decode(master_key_b64.trim())
        .map_err(|e| HermitError::Crypto {
            message: format!("Invalid base64url room key: {e}"),
        })?;
    decoded.try_into().map_err(|_| HermitError::Crypto {
        message: "Room master key must decode to exactly 32 bytes".into(),
    })
}

/// Build a `hermit://join?room=<uuid>&key=<base64url_32byte_key>` invite URI.
pub fn build_invite_link(room_id: &str, master_key: &[u8; 32]) -> Result<InviteLink, HermitError> {
    let parsed_uuid = Uuid::parse_str(room_id.trim()).map_err(|e| HermitError::InvalidInput {
        message: format!("Invalid room UUID '{room_id}': {e}"),
    })?;
    let canonical_room = parsed_uuid.to_string();
    let master_key_b64 = encode_master_key(master_key);
    let uri = format!("hermit://join?room={canonical_room}&key={master_key_b64}");
    Ok(InviteLink {
        room_id: canonical_room,
        master_key_b64,
        uri,
    })
}

/// Generate a new `hermit://join` invite link with a freshly generated 32-byte master key.
#[uniffi::export]
pub fn generate_invite_link(room_id: String) -> Result<InviteLink, HermitError> {
    let key = generate_room_master_key();
    build_invite_link(&room_id, &key)
}

/// Parse and validate a `hermit://join?room=<uuid>&key=<base64url_32byte_key>` URI.
#[uniffi::export]
pub fn parse_invite_link(uri: String) -> Result<InviteLink, HermitError> {
    let url = Url::parse(uri.trim()).map_err(|e| HermitError::InvalidInput {
        message: format!("Malformed invite URI: {e}"),
    })?;
    if url.scheme() != "hermit" || url.host_str() != Some("join") {
        return Err(HermitError::InvalidInput {
            message: "Invite link must use hermit://join".into(),
        });
    }

    let mut room_val: Option<String> = None;
    let mut key_val: Option<String> = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "room" => room_val = Some(v.into_owned()),
            "key" => key_val = Some(v.into_owned()),
            _ => {}
        }
    }

    let room_raw = room_val.ok_or_else(|| HermitError::InvalidInput {
        message: "Invite link missing 'room' parameter".into(),
    })?;
    let key_raw = key_val.ok_or_else(|| HermitError::InvalidInput {
        message: "Invite link missing 'key' parameter".into(),
    })?;

    let key = decode_master_key(&key_raw)?;
    build_invite_link(&room_raw, &key)
}

/// Derive a per-channel 32-byte encryption key via `BLAKE3(master_key || channel_id)`.
pub fn derive_channel_key(master_key: &[u8; 32], channel_id: &str) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(master_key);
    hasher.update(channel_id.as_bytes());
    *hasher.finalize().as_bytes()
}

/// Derive a deterministic 32-byte key for a 1-on-1 DM channel from a shared room/DM secret or sorted pubkeys.
/// Note: For real E2EE DMs without ECDH, both peers exchange an invite or derive from a shared DM key;
/// when creating a DM channel locally we generate a fresh 32-byte DM key or accept an explicit key.
pub fn derive_channel_key_b64(master_key_b64: &str, channel_id: &str) -> Result<[u8; 32], HermitError> {
    let master = decode_master_key(master_key_b64)?;
    Ok(derive_channel_key(&master, channel_id))
}

/// Encrypt plaintext client-side using `ChaCha20-Poly1305` with a random 12-byte nonce
/// and the derived per-channel key `BLAKE3(master_key || channel_id)`.
pub fn encrypt_for_channel(
    master_key: &[u8; 32],
    channel_id: &str,
    plaintext: &[u8],
) -> Result<EncryptedPacket, HermitError> {
    let channel_key = derive_channel_key(master_key, channel_id);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&channel_key));

    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| HermitError::Crypto {
            message: format!("ChaCha20-Poly1305 encryption failed: {e}"),
        })?;

    if ciphertext.len() > MAX_CIPHERTEXT_BYTES {
        return Err(HermitError::PayloadTooLarge {
            size: ciphertext.len() as u64,
        });
    }

    Ok(EncryptedPacket {
        nonce: nonce_bytes.to_vec(),
        ciphertext,
    })
}

/// Decrypt a channel ciphertext packet using `ChaCha20-Poly1305`.
pub fn decrypt_for_channel(
    master_key: &[u8; 32],
    channel_id: &str,
    nonce_bytes: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, HermitError> {
    let nonce_arr: [u8; 12] = nonce_bytes.try_into().map_err(|_| HermitError::Crypto {
        message: "ChaCha20-Poly1305 nonce must be 12 bytes".into(),
    })?;
    let channel_key = derive_channel_key(master_key, channel_id);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&channel_key));
    cipher
        .decrypt(Nonce::from_slice(&nonce_arr), ciphertext)
        .map_err(|_| HermitError::Crypto {
            message: "Decryption failed (wrong channel key or tampered ciphertext)".into(),
        })
}

#[uniffi::export]
pub fn encrypt_channel_text(
    master_key_b64: String,
    channel_id: String,
    plaintext: String,
) -> Result<EncryptedPacket, HermitError> {
    let master_key = decode_master_key(&master_key_b64)?;
    encrypt_for_channel(&master_key, &channel_id, plaintext.as_bytes())
}

#[uniffi::export]
pub fn decrypt_channel_text(
    master_key_b64: String,
    channel_id: String,
    packet: EncryptedPacket,
) -> Result<String, HermitError> {
    let master_key = decode_master_key(&master_key_b64)?;
    let bytes = decrypt_for_channel(&master_key, &channel_id, &packet.nonce, &packet.ciphertext)?;
    String::from_utf8(bytes).map_err(|e| HermitError::Crypto {
        message: format!("Decrypted payload is not valid UTF-8: {e}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_link_roundtrip() {
        let room_id = Uuid::new_v4().to_string();
        let link = generate_invite_link(room_id.clone()).unwrap();
        assert!(link.uri.starts_with("hermit://join?room="));
        let parsed = parse_invite_link(link.uri.clone()).unwrap();
        assert_eq!(parsed, link);
    }

    #[test]
    fn invite_link_rejects_invalid_key_or_scheme() {
        assert!(parse_invite_link("https://example.com/join?room=1&key=2".into()).is_err());
        let room_id = Uuid::new_v4().to_string();
        assert!(parse_invite_link(format!("hermit://join?room={room_id}&key=too_short")).is_err());
    }

    #[test]
    fn channel_key_isolation_and_aead_roundtrip() {
        let master = generate_room_master_key();
        let text_channel = "11111111-1111-1111-1111-111111111111";
        let voice_channel = "22222222-2222-2222-2222-222222222222";

        let pkt = encrypt_for_channel(&master, text_channel, b"Zero-leak Hermit message").unwrap();
        assert_eq!(pkt.nonce.len(), 12);

        let plain = decrypt_for_channel(&master, text_channel, &pkt.nonce, &pkt.ciphertext).unwrap();
        assert_eq!(plain, b"Zero-leak Hermit message");

        // Key derived for voice channel cannot decrypt text channel payload
        assert!(decrypt_for_channel(&master, voice_channel, &pkt.nonce, &pkt.ciphertext).is_err());

        // Different master key cannot decrypt
        let wrong_master = generate_room_master_key();
        assert!(decrypt_for_channel(&wrong_master, text_channel, &pkt.nonce, &pkt.ciphertext).is_err());
    }
}
