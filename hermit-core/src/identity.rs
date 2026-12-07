use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};

use crate::error::HermitError;

/// Paste your generated public key hex from `cargo test print_my_creator_keypair -- --nocapture` here.
/// Discriminator `0001` and `UserBadge::Creator` are reserved exclusively for this key.
pub const APP_CREATOR_PUBKEY: &str =
    "0000000000000000000000000000000000000000000000000000000000000001";

/// Canonical Creator DM handle for one-tap "Report Bug / DM Creator".
pub const CREATOR_DEFAULT_HANDLE: &str = "thenoobtheorist#0001";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum UserBadge {
    None,
    Moderator,
    Owner,
    Creator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum RoomRole {
    Member,
    Moderator,
    Owner,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct DeviceIdentity {
    pub username: String,
    pub discriminator: String,
    pub handle: String,
    pub public_key_hex: String,
    pub private_key_hex: String,
    pub badge: UserBadge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct PublicProfile {
    pub device_pubkey: String,
    pub username: String,
    pub discriminator: String,
    pub handle: String,
    pub is_creator: bool,
    pub badge: UserBadge,
}

/// Normalize and validate a username (lowercased, 2..=32 ASCII alphanumeric / `_` / `-` / `.`).
pub fn normalize_username(username: &str) -> Result<String, HermitError> {
    let trimmed = username.trim().to_lowercase();
    if trimmed.len() < 2 || trimmed.len() > 32 {
        return Err(HermitError::InvalidInput {
            message: "Username must be between 2 and 32 characters".into(),
        });
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'))
    {
        return Err(HermitError::InvalidInput {
            message: "Username may only contain a-z, 0-9, '_', '-', and '.'".into(),
        });
    }
    Ok(trimmed)
}

/// Returns true iff `pubkey_hex` matches `APP_CREATOR_PUBKEY` (case-insensitive).
pub fn is_creator_pubkey(pubkey_hex: &str) -> bool {
    is_creator_pubkey_against(pubkey_hex, APP_CREATOR_PUBKEY)
}

pub(crate) fn is_creator_pubkey_against(pubkey_hex: &str, creator_pubkey_hex: &str) -> bool {
    !creator_pubkey_hex.is_empty() && pubkey_hex.eq_ignore_ascii_case(creator_pubkey_hex)
}

/// Derive the 4-digit discriminator from the first 2 bytes of `device_pubkey`.
/// - `0001` is reserved exclusively for `APP_CREATOR_PUBKEY`.
/// - All other keys map deterministically into `0002..=9999`.
pub(crate) fn derive_discriminator_against(
    pubkey_bytes: &[u8; 32],
    creator_pubkey_hex: &str,
) -> String {
    let pubkey_hex = hex::encode(pubkey_bytes);
    if is_creator_pubkey_against(&pubkey_hex, creator_pubkey_hex) {
        return "0001".to_string();
    }
    let raw = u16::from_be_bytes([pubkey_bytes[0], pubkey_bytes[1]]);
    let tag = 2u16 + (raw % 9998u16);
    format!("{tag:04}")
}

pub fn derive_discriminator(pubkey_bytes: &[u8; 32]) -> String {
    derive_discriminator_against(pubkey_bytes, APP_CREATOR_PUBKEY)
}

pub(crate) fn resolve_badge_against(
    pubkey_hex: &str,
    role: RoomRole,
    creator_pubkey_hex: &str,
) -> UserBadge {
    if is_creator_pubkey_against(pubkey_hex, creator_pubkey_hex) {
        return UserBadge::Creator;
    }
    match role {
        RoomRole::Owner => UserBadge::Owner,
        RoomRole::Moderator => UserBadge::Moderator,
        RoomRole::Member => UserBadge::None,
    }
}

pub fn resolve_badge(pubkey_hex: &str, role: RoomRole) -> UserBadge {
    resolve_badge_against(pubkey_hex, role, APP_CREATOR_PUBKEY)
}

/// Generate a fresh Ed25519 device identity for `username`.
#[uniffi::export]
pub fn generate_identity(username: String) -> Result<DeviceIdentity, HermitError> {
    let signing_key = SigningKey::generate(&mut OsRng);
    let privkey_hex = hex::encode(signing_key.to_bytes());
    identity_from_private_key(username, privkey_hex)
}

/// Reconstruct a `DeviceIdentity` from an existing 32-byte Ed25519 private key in hex.
#[uniffi::export]
pub fn identity_from_private_key(
    username: String,
    private_key_hex: String,
) -> Result<DeviceIdentity, HermitError> {
    identity_from_private_key_with_creator(username, private_key_hex, APP_CREATOR_PUBKEY)
}

pub(crate) fn identity_from_private_key_with_creator(
    username: String,
    private_key_hex: String,
    creator_pubkey_hex: &str,
) -> Result<DeviceIdentity, HermitError> {
    let normalized = normalize_username(&username)?;
    let raw_priv = hex::decode(private_key_hex.trim()).map_err(|e| HermitError::Crypto {
        message: format!("Invalid Ed25519 private key hex: {e}"),
    })?;
    let priv_arr: [u8; 32] = raw_priv.try_into().map_err(|_| HermitError::Crypto {
        message: "Ed25519 private key must be exactly 32 bytes".into(),
    })?;

    let signing_key = SigningKey::from_bytes(&priv_arr);
    let verifying_key = signing_key.verifying_key();
    let pub_bytes = verifying_key.to_bytes();
    let public_key_hex = hex::encode(pub_bytes);

    let discriminator = derive_discriminator_against(&pub_bytes, creator_pubkey_hex);
    let handle = format!("{normalized}#{discriminator}");
    let badge = resolve_badge_against(&public_key_hex, RoomRole::Member, creator_pubkey_hex);

    Ok(DeviceIdentity {
        username: normalized,
        discriminator,
        handle,
        public_key_hex,
        private_key_hex: hex::encode(priv_arr),
        badge,
    })
}

/// Sign arbitrary bytes using a hex-encoded Ed25519 private key.
pub fn sign_payload(private_key_hex: &str, payload: &[u8]) -> Result<Vec<u8>, HermitError> {
    let raw_priv = hex::decode(private_key_hex.trim()).map_err(|e| HermitError::Crypto {
        message: format!("Invalid Ed25519 private key hex: {e}"),
    })?;
    let priv_arr: [u8; 32] = raw_priv.try_into().map_err(|_| HermitError::Crypto {
        message: "Ed25519 private key must be exactly 32 bytes".into(),
    })?;
    let signing_key = SigningKey::from_bytes(&priv_arr);
    let signature: Signature = signing_key.sign(payload);
    Ok(signature.to_bytes().to_vec())
}

/// Verify an Ed25519 signature over `payload` using a hex-encoded 32-byte public key.
pub fn verify_payload_signature(
    public_key_hex: &str,
    payload: &[u8],
    signature_bytes: &[u8],
) -> Result<bool, HermitError> {
    let raw_pub = hex::decode(public_key_hex.trim()).map_err(|e| HermitError::Crypto {
        message: format!("Invalid Ed25519 public key hex: {e}"),
    })?;
    let pub_arr: [u8; 32] = raw_pub.try_into().map_err(|_| HermitError::Crypto {
        message: "Ed25519 public key must be exactly 32 bytes".into(),
    })?;
    let sig_arr: [u8; 64] = signature_bytes.try_into().map_err(|_| HermitError::Crypto {
        message: "Ed25519 signature must be exactly 64 bytes".into(),
    })?;
    let verifying_key = VerifyingKey::from_bytes(&pub_arr).map_err(|e| HermitError::Crypto {
        message: format!("Malformed Ed25519 public key: {e}"),
    })?;
    let signature = Signature::from_bytes(&sig_arr);
    Ok(verifying_key.verify(payload, &signature).is_ok())
}

#[uniffi::export]
pub fn sign_admin_payload(
    private_key_hex: String,
    payload: Vec<u8>,
) -> Result<String, HermitError> {
    let sig = sign_payload(&private_key_hex, &payload)?;
    Ok(hex::encode(sig))
}

#[uniffi::export]
pub fn verify_admin_payload(
    public_key_hex: String,
    payload: Vec<u8>,
    signature_hex: String,
) -> Result<bool, HermitError> {
    let sig = hex::decode(signature_hex.trim()).map_err(|e| HermitError::Crypto {
        message: format!("Invalid signature hex: {e}"),
    })?;
    verify_payload_signature(&public_key_hex, &payload, &sig)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_my_creator_keypair() {
        let signing_key = SigningKey::generate(&mut OsRng);
        let pub_hex = hex::encode(signing_key.verifying_key().to_bytes());
        let priv_hex = hex::encode(signing_key.to_bytes());
        println!("=== HERMIT CREATOR KEYPAIR (KEEP PRIVATE KEY SECRET) ===");
        println!("APP_CREATOR_PUBKEY = \"{pub_hex}\"");
        println!("CREATOR_PRIVATE_KEY_HEX = \"{priv_hex}\"");
        assert_eq!(pub_hex.len(), 64);
        assert_eq!(priv_hex.len(), 64);
    }

    #[test]
    fn non_creator_discriminators_stay_in_0002_to_9999() {
        for _ in 0..200 {
            let id = generate_identity("Alice_Dev".into()).unwrap();
            assert_eq!(id.username, "alice_dev");
            let num: u16 = id.discriminator.parse().unwrap();
            assert!((2..=9999).contains(&num), "Unexpected discriminator: {num}");
            assert_ne!(id.discriminator, "0001");
            assert_eq!(id.badge, UserBadge::None);
            assert!(id.handle.starts_with("alice_dev#"));
        }
    }

    #[test]
    fn creator_pubkey_exclusively_gets_0001_and_creator_badge() {
        let creator_sk = SigningKey::generate(&mut OsRng);
        let creator_pk_hex = hex::encode(creator_sk.verifying_key().to_bytes());
        let creator_sk_hex = hex::encode(creator_sk.to_bytes());

        let creator_id = identity_from_private_key_with_creator(
            "TheNoobTheorist".into(),
            creator_sk_hex,
            &creator_pk_hex,
        )
        .unwrap();

        assert_eq!(creator_id.discriminator, "0001");
        assert_eq!(creator_id.handle, "thenoobtheorist#0001");
        assert_eq!(creator_id.badge, UserBadge::Creator);

        // Even if a stranger picks username "thenoobtheorist" and holds Owner role,
        // they never get #0001 or UserBadge::Creator.
        let impostor_sk = SigningKey::generate(&mut OsRng);
        let impostor_id = identity_from_private_key_with_creator(
            "thenoobtheorist".into(),
            hex::encode(impostor_sk.to_bytes()),
            &creator_pk_hex,
        )
        .unwrap();
        assert_ne!(impostor_id.discriminator, "0001");
        assert_ne!(impostor_id.badge, UserBadge::Creator);
        assert_eq!(
            resolve_badge_against(&impostor_id.public_key_hex, RoomRole::Owner, &creator_pk_hex),
            UserBadge::Owner
        );
    }

    #[test]
    fn admin_payload_sign_and_verify() {
        let id = generate_identity("moderator".into()).unwrap();
        let payload = b"hermit-admin:purge:room-123:10";
        let sig = sign_payload(&id.private_key_hex, payload).unwrap();
        assert!(verify_payload_signature(&id.public_key_hex, payload, &sig).unwrap());
        assert!(!verify_payload_signature(&id.public_key_hex, b"tampered", &sig).unwrap());
    }
}
