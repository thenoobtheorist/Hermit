pub mod backup;
pub mod bot;
pub mod crypto;
pub mod error;
pub mod identity;
pub mod realtime;
pub mod storage;
pub mod webrtc_signaling;

uniffi::setup_scaffolding!();
