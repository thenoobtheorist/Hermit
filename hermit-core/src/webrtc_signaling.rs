use serde::{Deserialize, Serialize};

use crate::error::HermitError;
use crate::identity::{sign_payload, verify_payload_signature};

/// Google's free public STUN servers used by default for Unlimited P2P Mesh WebRTC.
pub const GOOGLE_FREE_STUN_SERVERS: &[&str] = &[
    "stun:stun.l.google.com:19302",
    "stun:stun1.l.google.com:19302",
    "stun:stun2.l.google.com:19302",
    "stun:stun3.l.google.com:19302",
    "stun:stun4.l.google.com:19302",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct IceServerConfig {
    pub urls: Vec<String>,
    pub username: Option<String>,
    pub credential: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct P2PMeshConfig {
    pub channel_id: String,
    pub local_pubkey: String,
    pub local_handle: String,
    pub ice_servers: Vec<IceServerConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum WebRtcSignalKind {
    Join,
    Leave,
    Offer,
    Answer,
    IceCandidate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct WebRtcSignal {
    pub channel_id: String,
    pub from_pubkey: String,
    pub from_handle: String,
    pub to_pubkey: Option<String>,
    pub kind: WebRtcSignalKind,
    pub sdp: Option<String>,
    pub candidate: Option<String>,
    pub sdp_mid: Option<String>,
    pub sdp_m_line_index: Option<i32>,
    pub signature_hex: String,
}

#[uniffi::export(callback_interface)]
pub trait WebRtcSignalListener: Send + Sync {
    fn on_signal(&self, signal: WebRtcSignal);
    fn on_signaling_state(&self, connected: bool, status: String);
    fn on_error(&self, message: String);
}

/// Resolve ICE server configurations. Uses custom STUN URLs if provided,
/// otherwise defaults to Google's free STUN servers.
pub fn resolve_ice_servers(custom_stun_servers: &[String]) -> Vec<IceServerConfig> {
    let custom: Vec<String> = custom_stun_servers
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if !custom.is_empty() {
        return vec![IceServerConfig {
            urls: custom,
            username: None,
            credential: None,
        }];
    }

    vec![IceServerConfig {
        urls: GOOGLE_FREE_STUN_SERVERS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        username: None,
        credential: None,
    }]
}

#[uniffi::export]
pub fn default_google_stun_servers() -> Vec<String> {
    GOOGLE_FREE_STUN_SERVERS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn canonical_signal_bytes(sig: &WebRtcSignal) -> Result<Vec<u8>, HermitError> {
    let kind_str = serde_json::to_string(&sig.kind)?;
    Ok(format!(
        "hermit-rtc:v1:{}:{}:{}:{}:{}:{}:{}:{}",
        sig.channel_id,
        sig.from_pubkey,
        sig.to_pubkey.as_deref().unwrap_or("*"),
        kind_str,
        sig.sdp.as_deref().unwrap_or(""),
        sig.candidate.as_deref().unwrap_or(""),
        sig.sdp_mid.as_deref().unwrap_or(""),
        sig.sdp_m_line_index.unwrap_or(-1)
    )
    .into_bytes())
}

pub fn sign_webrtc_signal(
    mut signal: WebRtcSignal,
    private_key_hex: &str,
) -> Result<WebRtcSignal, HermitError> {
    let bytes = canonical_signal_bytes(&signal)?;
    let sig = sign_payload(private_key_hex, &bytes)?;
    signal.signature_hex = hex::encode(sig);
    Ok(signal)
}

pub fn verify_webrtc_signal(signal: &WebRtcSignal) -> Result<bool, HermitError> {
    let bytes = canonical_signal_bytes(signal)?;
    let sig = hex::decode(signal.signature_hex.trim()).map_err(|e| HermitError::Crypto {
        message: format!("Invalid WebRTC signal signature hex: {e}"),
    })?;
    verify_payload_signature(&signal.from_pubkey, &bytes, &sig)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::generate_identity;

    #[test]
    fn resolves_google_free_stun_servers_by_default() {
        let ice = resolve_ice_servers(&[]);
        assert_eq!(ice.len(), 1);
        assert!(ice[0].urls.contains(&"stun:stun.l.google.com:19302".to_string()));
        assert_eq!(ice[0].urls.len(), 5);

        let custom = resolve_ice_servers(&["stun:custom.example.org:3478".into()]);
        assert_eq!(custom[0].urls, vec!["stun:custom.example.org:3478"]);
    }

    #[test]
    fn signs_and_verifies_p2p_mesh_webrtc_signals() {
        let id = generate_identity("jotaro".into()).unwrap();
        let signal = WebRtcSignal {
            channel_id: "voice-1".into(),
            from_pubkey: id.public_key_hex.clone(),
            from_handle: id.handle.clone(),
            to_pubkey: Some("peer-pubkey".into()),
            kind: WebRtcSignalKind::Offer,
            sdp: Some("v=0\r\no=- 123 2 IN IP4 127.0.0.1".into()),
            candidate: None,
            sdp_mid: None,
            sdp_m_line_index: None,
            signature_hex: String::new(),
        };

        let signed = sign_webrtc_signal(signal, &id.private_key_hex).unwrap();
        assert!(verify_webrtc_signal(&signed).unwrap());

        let mut tampered = signed.clone();
        tampered.sdp = Some("v=0\r\ntampered".into());
        assert!(!verify_webrtc_signal(&tampered).unwrap());
    }
}
