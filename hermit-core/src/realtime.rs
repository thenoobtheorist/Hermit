use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use reqwest::Client as HttpClient;
use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};
use url::Url;
use uuid::Uuid;

use crate::backup;
use crate::bot::{
    format_era_badge, parse_slash_command, sign_command, verify_and_authorize_command,
    SignedCommandEnvelope, SlashCommand, StandEffect,
};
use crate::crypto::{
    build_invite_link, decrypt_for_channel, decode_master_key, encode_master_key,
    encrypt_for_channel, generate_room_master_key, parse_invite_link, InviteLink,
};
use crate::error::HermitError;
use crate::identity::{
    generate_identity, is_creator_pubkey, resolve_badge, sign_payload, verify_payload_signature,
    DeviceIdentity, PublicProfile, RoomRole, UserBadge, APP_CREATOR_PUBKEY, CREATOR_DEFAULT_HANDLE,
};
use crate::storage::{ChannelInfo, ChannelKind, ChatMessage, LocalStore, RetentionPolicy, SavedRoom};
use crate::webrtc_signaling::{
    resolve_ice_servers, sign_webrtc_signal, verify_webrtc_signal, P2PMeshConfig, WebRtcSignal,
    WebRtcSignalKind, WebRtcSignalListener,
};

fn apply_supabase_auth(
    req: reqwest::RequestBuilder,
    anon_key: &str,
) -> reqwest::RequestBuilder {
    let req = req.header("apikey", anon_key);
    // Legacy Supabase anon keys are 3-part JWTs; new sb_publishable_* keys use `apikey` only.
    if anon_key.split('.').count() == 3 {
        req.header("Authorization", format!("Bearer {anon_key}"))
    } else {
        req
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct BackendConfig {
    pub supabase_url: String,
    pub supabase_anon_key: String,
    pub custom_stun_servers: Vec<String>,
}

impl BackendConfig {
    pub fn from_compile_env() -> Self {
        Self {
            supabase_url: option_env!("HERMIT_SUPABASE_URL")
                .unwrap_or("")
                .trim_end_matches('/')
                .to_string(),
            supabase_anon_key: option_env!("HERMIT_SUPABASE_ANON_KEY")
                .unwrap_or("")
                .to_string(),
            custom_stun_servers: Vec::new(),
        }
    }

    pub fn is_supabase_configured(&self) -> bool {
        !self.supabase_url.trim().is_empty() && !self.supabase_anon_key.trim().is_empty()
    }
}

#[uniffi::export]
pub fn default_backend_config() -> BackendConfig {
    BackendConfig::from_compile_env()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct RoomCreated {
    pub room: SavedRoom,
    pub channels: Vec<ChannelInfo>,
    pub invite_link: InviteLink,
}

#[uniffi::export(callback_interface)]
pub trait MessageListener: Send + Sync {
    fn on_message(&self, message: ChatMessage);
    fn on_stand_effect(&self, effect: StandEffect);
    fn on_connection_state(&self, connected: bool, status: String);
    fn on_error(&self, message: String);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WireEnvelope {
    version: u32,
    sender_handle: String,
    content: String,
    display_timestamp: Option<String>,
    era_badge: Option<String>,
    signed_command: Option<SignedCommandEnvelope>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SupabaseProfileRow {
    device_pubkey: String,
    username: String,
    discriminator: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    handle: Option<String>,
    is_creator: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct SupabaseRoomRow {
    id: String,
    name: String,
    owner_pubkey: String,
    #[serde(default)]
    disable_fun_commands: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct SupabaseChannelRow {
    id: String,
    room_id: Option<String>,
    name: String,
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    dm_participant_a: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dm_participant_b: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SupabaseMessageRow {
    id: String,
    channel_id: String,
    sender_pubkey: String,
    nonce: String,
    ciphertext: String,
    signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    display_timestamp: Option<String>,
    #[serde(default)]
    erased_by_king_crimson: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
}

fn encode_pg_bytea(bytes: &[u8]) -> String {
    format!("\\x{}", hex::encode(bytes))
}

fn decode_pg_bytea(raw: &str) -> Result<Vec<u8>, HermitError> {
    let trimmed = raw.trim();
    let hex_part = trimmed
        .strip_prefix("\\x")
        .or_else(|| trimmed.strip_prefix("0x"))
        .unwrap_or(trimmed);
    hex::decode(hex_part).map_err(|e| HermitError::Crypto {
        message: format!("Invalid hex bytea from Supabase: {e}"),
    })
}

fn deterministic_uuid(seed: &[u8]) -> Uuid {
    let hash = blake3::hash(seed);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash.as_bytes()[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

fn derive_dm_key(my_pubkey: &str, peer_pubkey: &str, channel_id: &str) -> [u8; 32] {
    let (a, b) = if my_pubkey <= peer_pubkey {
        (my_pubkey, peer_pubkey)
    } else {
        (peer_pubkey, my_pubkey)
    };
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"hermit-dm:v1:");
    hasher.update(a.as_bytes());
    hasher.update(b":");
    hasher.update(b.as_bytes());
    hasher.update(b":");
    hasher.update(channel_id.as_bytes());
    *hasher.finalize().as_bytes()
}

#[derive(uniffi::Object)]
pub struct HermitClient {
    runtime: Runtime,
    http: HttpClient,
    store: LocalStore,
    identity: RwLock<DeviceIdentity>,
    config: RwLock<BackendConfig>,
    key_cache: RwLock<HashMap<String, [u8; 32]>>,
    ws_shutdown: Mutex<Option<watch::Sender<bool>>>,
    rtc_shutdown: Mutex<Option<watch::Sender<bool>>>,
    rtc_signal_tx: Mutex<Option<mpsc::UnboundedSender<WebRtcSignal>>>,
}

#[uniffi::export]
impl HermitClient {
    /// Initialize `HermitClient` backed by local SQLite storage at `db_path`.
    /// Loads existing Ed25519 identity from SQLite or generates a new one for `username`.
    #[uniffi::constructor]
    pub fn new(
        db_path: String,
        username: String,
        config: Option<BackendConfig>,
    ) -> Result<Arc<Self>, HermitError> {
        let store = LocalStore::open(&db_path)?;
        let identity = match store.load_identity()? {
            Some(existing) => existing,
            None => {
                let fresh = generate_identity(username)?;
                store.save_identity(&fresh)?;
                fresh
            }
        };

        let resolved_config = match config {
            Some(c) => {
                store.set_setting("backend_config", &serde_json::to_string(&c)?)?;
                c
            }
            None => match store.get_setting("backend_config")? {
                Some(json) => serde_json::from_str(&json).unwrap_or_else(|_| BackendConfig::from_compile_env()),
                None => BackendConfig::from_compile_env(),
            },
        };

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| HermitError::Network {
                message: format!("Failed to start Tokio runtime: {e}"),
            })?;

        let client = Arc::new(Self {
            runtime,
            http: HttpClient::new(),
            store,
            identity: RwLock::new(identity),
            config: RwLock::new(resolved_config),
            key_cache: RwLock::new(HashMap::new()),
            ws_shutdown: Mutex::new(None),
            rtc_shutdown: Mutex::new(None),
            rtc_signal_tx: Mutex::new(None),
        });

        client.warm_key_cache()?;
        Ok(client)
    }

    /// Restore a `.hermit` encrypted backup into `db_path` and return a ready `HermitClient`.
    #[uniffi::constructor]
    pub fn restore_from_backup(
        db_path: String,
        backup_bytes: Vec<u8>,
        password: String,
        config: Option<BackendConfig>,
    ) -> Result<Arc<Self>, HermitError> {
        let store = LocalStore::open(&db_path)?;
        let restored_identity = backup::restore_into_store(&store, &backup_bytes, &password)?;
        drop(store);
        Self::new(db_path, restored_identity.username, config)
    }

    pub fn get_identity(&self) -> DeviceIdentity {
        self.identity.read().unwrap().clone()
    }

    pub fn get_backend_config(&self) -> BackendConfig {
        self.config.read().unwrap().clone()
    }

    pub fn update_backend_config(&self, config: BackendConfig) -> Result<(), HermitError> {
        let mut normalized = config;
        normalized.supabase_url = normalized.supabase_url.trim_end_matches('/').to_string();
        self.store
            .set_setting("backend_config", &serde_json::to_string(&normalized)?)?;
        *self.config.write().unwrap() = normalized;
        Ok(())
    }

    /// Register or refresh the local Ed25519 profile (`username#tag`) on Supabase.
    pub fn register_profile(&self) -> Result<PublicProfile, HermitError> {
        let id = self.get_identity();
        let profile = PublicProfile {
            device_pubkey: id.public_key_hex.clone(),
            username: id.username.clone(),
            discriminator: id.discriminator.clone(),
            handle: id.handle.clone(),
            is_creator: is_creator_pubkey(&id.public_key_hex),
            badge: id.badge,
        };

        let cfg = self.get_backend_config();
        if !cfg.is_supabase_configured() {
            return Ok(profile);
        }

        let row = SupabaseProfileRow {
            device_pubkey: profile.device_pubkey.clone(),
            username: profile.username.clone(),
            discriminator: profile.discriminator.clone(),
            handle: None,
            is_creator: profile.is_creator,
        };

        self.runtime.block_on(async {
            let url = format!("{}/rest/v1/profiles", cfg.supabase_url);
            let resp = apply_supabase_auth(self.http.post(&url), &cfg.supabase_anon_key)
                .header("x-hermit-pubkey", &id.public_key_hex)
                .header("Prefer", "resolution=merge-duplicates")
                .json(&row)
                .send()
                .await?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(HermitError::Network {
                    message: format!("Profile registration failed ({status}): {body}"),
                });
            }
            Ok(())
        })?;

        Ok(profile)
    }

    /// Look up another user by `username#tag` (lowercased).
    pub fn lookup_profile_by_handle(&self, handle: String) -> Result<PublicProfile, HermitError> {
        let normalized = handle.trim().to_lowercase();
        let cfg = self.get_backend_config();

        if !cfg.is_supabase_configured() {
            if normalized == CREATOR_DEFAULT_HANDLE {
                return Ok(PublicProfile {
                    device_pubkey: APP_CREATOR_PUBKEY.to_string(),
                    username: "thenoobtheorist".into(),
                    discriminator: "0001".into(),
                    handle: CREATOR_DEFAULT_HANDLE.into(),
                    is_creator: true,
                    badge: UserBadge::Creator,
                });
            }
            return Err(HermitError::Network {
                message: "Supabase backend URL/Anon Key not configured".into(),
            });
        }

        self.runtime.block_on(async {
            let mut url = Url::parse(&format!("{}/rest/v1/profiles", cfg.supabase_url)).map_err(
                |e| HermitError::InvalidInput {
                    message: format!("Invalid Supabase URL: {e}"),
                },
            )?;
            url.query_pairs_mut()
                .append_pair("handle", &format!("eq.{normalized}"))
                .append_pair("select", "device_pubkey,username,discriminator,handle,is_creator")
                .append_pair("limit", "1");

            let resp = apply_supabase_auth(self.http.get(url), &cfg.supabase_anon_key)
                .send()
                .await?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(HermitError::Network {
                    message: format!("Profile lookup failed ({status}): {body}"),
                });
            }
            let rows: Vec<SupabaseProfileRow> = resp.json().await?;
            let row = rows.into_iter().next().ok_or_else(|| HermitError::InvalidInput {
                message: format!("User '{normalized}' not found"),
            })?;
            let is_creator = is_creator_pubkey(&row.device_pubkey);
            let badge = resolve_badge(&row.device_pubkey, RoomRole::Member);
            Ok(PublicProfile {
                handle: row
                    .handle
                    .unwrap_or_else(|| format!("{}#{}", row.username, row.discriminator)),
                device_pubkey: row.device_pubkey,
                username: row.username,
                discriminator: row.discriminator,
                is_creator,
                badge,
            })
        })
    }

    /// Create a new E2EE room with default `#general` (text) and `lounge` (voice) channels,
    /// returning the shareable `hermit://join?room=...&key=...` link.
    pub fn create_room(&self, name: String) -> Result<RoomCreated, HermitError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(HermitError::InvalidInput {
                message: "Room name cannot be empty".into(),
            });
        }

        let room_id = Uuid::new_v4().to_string();
        let master_key = generate_room_master_key();
        let invite_link = build_invite_link(&room_id, &master_key)?;
        let now_ms = Utc::now().timestamp_millis();

        let room = SavedRoom {
            room_id: room_id.clone(),
            name: trimmed.to_string(),
            invite_uri: invite_link.uri.clone(),
            master_key_b64: invite_link.master_key_b64.clone(),
            disable_fun_commands: false,
            created_at_ms: now_ms,
        };

        let text_channel = ChannelInfo {
            channel_id: Uuid::new_v4().to_string(),
            room_id: Some(room_id.clone()),
            name: "general".into(),
            kind: ChannelKind::Text,
            peer_handle: None,
        };
        let voice_channel = ChannelInfo {
            channel_id: Uuid::new_v4().to_string(),
            room_id: Some(room_id.clone()),
            name: "lounge".into(),
            kind: ChannelKind::Voice,
            peer_handle: None,
        };

        let cfg = self.get_backend_config();
        let id = self.get_identity();
        if cfg.is_supabase_configured() {
            self.runtime.block_on(async {
                let room_row = SupabaseRoomRow {
                    id: room.room_id.clone(),
                    name: room.name.clone(),
                    owner_pubkey: id.public_key_hex.clone(),
                    disable_fun_commands: false,
                };
                self.post_json(&cfg, "/rest/v1/rooms", &room_row, &id.public_key_hex)
                    .await?;

                let ch_rows = vec![
                    SupabaseChannelRow {
                        id: text_channel.channel_id.clone(),
                        room_id: Some(room.room_id.clone()),
                        name: text_channel.name.clone(),
                        kind: "text".into(),
                        dm_participant_a: None,
                        dm_participant_b: None,
                    },
                    SupabaseChannelRow {
                        id: voice_channel.channel_id.clone(),
                        room_id: Some(room.room_id.clone()),
                        name: voice_channel.name.clone(),
                        kind: "voice".into(),
                        dm_participant_a: None,
                        dm_participant_b: None,
                    },
                ];
                self.post_json(&cfg, "/rest/v1/channels", &ch_rows, &id.public_key_hex)
                    .await?;
                Ok::<(), HermitError>(())
            })?;
        }

        self.store.save_room(&room)?;
        self.store.save_channel(&text_channel, None)?;
        self.store.save_channel(&voice_channel, None)?;

        {
            let mut cache = self.key_cache.write().unwrap();
            cache.insert(text_channel.channel_id.clone(), master_key);
            cache.insert(voice_channel.channel_id.clone(), master_key);
        }

        Ok(RoomCreated {
            room,
            channels: vec![text_channel, voice_channel],
            invite_link,
        })
    }

    /// Join a room via a `hermit://join?room=<uuid>&key=<base64url>` invite link.
    pub fn join_room_by_invite(&self, invite_uri: String) -> Result<SavedRoom, HermitError> {
        let link = parse_invite_link(invite_uri)?;
        let master_key = decode_master_key(&link.master_key_b64)?;
        let cfg = self.get_backend_config();

        let (room_name, disable_fun, remote_channels) = if cfg.is_supabase_configured() {
            self.runtime.block_on(async {
                let mut r_url = Url::parse(&format!("{}/rest/v1/rooms", cfg.supabase_url))
                    .map_err(|e| HermitError::InvalidInput {
                        message: format!("Invalid Supabase URL: {e}"),
                    })?;
                r_url
                    .query_pairs_mut()
                    .append_pair("id", &format!("eq.{}", link.room_id))
                    .append_pair("limit", "1");
                let r_resp = apply_supabase_auth(self.http.get(r_url), &cfg.supabase_anon_key)
                    .send()
                    .await?;
                let rooms: Vec<SupabaseRoomRow> = r_resp.json().await?;
                let room_row = rooms.into_iter().next().ok_or_else(|| HermitError::InvalidInput {
                    message: format!("Room {} not found on relay", link.room_id),
                })?;

                let mut c_url = Url::parse(&format!("{}/rest/v1/channels", cfg.supabase_url))
                    .map_err(|e| HermitError::InvalidInput {
                        message: format!("Invalid Supabase URL: {e}"),
                    })?;
                c_url
                    .query_pairs_mut()
                    .append_pair("room_id", &format!("eq.{}", link.room_id));
                let c_resp = apply_supabase_auth(self.http.get(c_url), &cfg.supabase_anon_key)
                    .send()
                    .await?;
                let ch_rows: Vec<SupabaseChannelRow> = c_resp.json().await?;
                let channels: Vec<ChannelInfo> = ch_rows
                    .into_iter()
                    .map(|c| ChannelInfo {
                        channel_id: c.id,
                        room_id: c.room_id,
                        name: c.name,
                        kind: ChannelKind::from_db(&c.kind),
                        peer_handle: None,
                    })
                    .collect();

                Ok::<_, HermitError>((room_row.name, room_row.disable_fun_commands, channels))
            })?
        } else {
            (
                format!("Room {}", &link.room_id[..8]),
                false,
                vec![ChannelInfo {
                    channel_id: deterministic_uuid(format!("{}:general", link.room_id).as_bytes())
                        .to_string(),
                    room_id: Some(link.room_id.clone()),
                    name: "general".into(),
                    kind: ChannelKind::Text,
                    peer_handle: None,
                }],
            )
        };

        let saved = SavedRoom {
            room_id: link.room_id,
            name: room_name,
            invite_uri: link.uri,
            master_key_b64: link.master_key_b64,
            disable_fun_commands: disable_fun,
            created_at_ms: Utc::now().timestamp_millis(),
        };

        self.store.save_room(&saved)?;
        let mut cache = self.key_cache.write().unwrap();
        for ch in remote_channels {
            self.store.save_channel(&ch, None)?;
            cache.insert(ch.channel_id, master_key);
        }

        Ok(saved)
    }

    pub fn create_channel(
        &self,
        room_id: String,
        name: String,
        kind: ChannelKind,
    ) -> Result<ChannelInfo, HermitError> {
        let room = self
            .store
            .get_room(&room_id)?
            .ok_or_else(|| HermitError::InvalidInput {
                message: format!("Unknown room '{room_id}'"),
            })?;
        let master_key = decode_master_key(&room.master_key_b64)?;

        let ch = ChannelInfo {
            channel_id: Uuid::new_v4().to_string(),
            room_id: Some(room_id.clone()),
            name: name.trim().to_lowercase(),
            kind,
            peer_handle: None,
        };

        let cfg = self.get_backend_config();
        let id = self.get_identity();
        if cfg.is_supabase_configured() {
            self.runtime.block_on(async {
                let row = SupabaseChannelRow {
                    id: ch.channel_id.clone(),
                    room_id: Some(room_id),
                    name: ch.name.clone(),
                    kind: ch.kind.as_str().to_string(),
                    dm_participant_a: None,
                    dm_participant_b: None,
                };
                self.post_json(&cfg, "/rest/v1/channels", &row, &id.public_key_hex)
                    .await
            })?;
        }

        self.store.save_channel(&ch, None)?;
        self.key_cache
            .write()
            .unwrap()
            .insert(ch.channel_id.clone(), master_key);
        Ok(ch)
    }

    /// Start or resume a 1-on-1 DM by `username#tag` lookup.
    pub fn start_dm(&self, target_handle: String) -> Result<ChannelInfo, HermitError> {
        let peer = self.lookup_profile_by_handle(target_handle)?;
        let id = self.get_identity();

        let (a, b) = if id.public_key_hex <= peer.device_pubkey {
            (id.public_key_hex.clone(), peer.device_pubkey.clone())
        } else {
            (peer.device_pubkey.clone(), id.public_key_hex.clone())
        };

        let deterministic_seed = format!("hermit-dm:{a}:{b}");
        let channel_id = deterministic_uuid(deterministic_seed.as_bytes()).to_string();
        let dm_key = derive_dm_key(&a, &b, &channel_id);
        let dm_key_b64 = encode_master_key(&dm_key);

        let channel = ChannelInfo {
            channel_id: channel_id.clone(),
            room_id: None,
            name: format!("DM · {}", peer.handle),
            kind: ChannelKind::Dm,
            peer_handle: Some(peer.handle.clone()),
        };

        let cfg = self.get_backend_config();
        if cfg.is_supabase_configured() {
            self.runtime.block_on(async {
                let row = SupabaseChannelRow {
                    id: channel.channel_id.clone(),
                    room_id: None,
                    name: channel.name.clone(),
                    kind: "dm".into(),
                    dm_participant_a: Some(a),
                    dm_participant_b: Some(b),
                };
                // Ignore conflict if DM row already exists
                let _ = self
                    .post_json(&cfg, "/rest/v1/channels", &row, &id.public_key_hex)
                    .await;
            });
        }

        self.store.save_channel(&channel, Some(&dm_key_b64))?;
        self.key_cache.write().unwrap().insert(channel_id, dm_key);
        Ok(channel)
    }

    /// One-tap "Report Bug / DM Creator" flow targeting `thenoobtheorist#0001`.
    pub fn open_creator_bug_report_dm(&self) -> Result<ChannelInfo, HermitError> {
        self.start_dm(CREATOR_DEFAULT_HANDLE.to_string())
    }

    /// Encrypt, sign, push to Supabase (if configured), and persist a message or slash command locally.
    pub fn send_message(&self, channel_id: String, text: String) -> Result<ChatMessage, HermitError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(HermitError::InvalidInput {
                message: "Message cannot be empty".into(),
            });
        }

        let master_key = self.resolve_channel_master_key(&channel_id)?;
        let id = self.get_identity();
        let now_ms = Utc::now().timestamp_millis();

        let room_id = self
            .store
            .list_all_channels()?
            .into_iter()
            .find(|c| c.channel_id == channel_id)
            .and_then(|c| c.room_id)
            .unwrap_or_else(|| channel_id.clone());
        let room_disable_fun = self
            .store
            .get_room(&room_id)?
            .map(|r| r.disable_fun_commands)
            .unwrap_or(false);

        let parsed_cmd = parse_slash_command(trimmed.to_string())?;
        let mut display_timestamp: Option<String> = None;
        let mut era_badge: Option<String> = None;
        let mut display_content = trimmed.to_string();
        let mut signed_command: Option<SignedCommandEnvelope> = None;

        if let Some(cmd) = parsed_cmd {
            let envelope = sign_command(
                cmd.clone(),
                room_id.clone(),
                channel_id.clone(),
                now_ms,
                id.public_key_hex.clone(),
                &id.private_key_hex,
            )?;
            let role = if is_creator_pubkey(&id.public_key_hex) {
                RoomRole::Owner
            } else {
                RoomRole::Member
            };
            verify_and_authorize_command(&envelope, role, room_disable_fun, None)?;

            if let SlashCommand::TimeTravel { ref date, ref message } = cmd {
                display_timestamp = Some(format!("{date}T00:00:00Z"));
                era_badge = Some(format_era_badge(date)?);
                display_content = message.clone();
            } else if let SlashCommand::KingCrimson { count } = cmd {
                let _ = self.store.mark_last_n_erased(&channel_id, count)?;
            }
            signed_command = Some(envelope);
        }

        let wire = WireEnvelope {
            version: 1,
            sender_handle: id.handle.clone(),
            content: display_content.clone(),
            display_timestamp: display_timestamp.clone(),
            era_badge: era_badge.clone(),
            signed_command,
        };
        let wire_bytes = serde_json::to_vec(&wire)?;
        let packet = encrypt_for_channel(&master_key, &channel_id, &wire_bytes)?;

        let mut sig_input = Vec::with_capacity(packet.nonce.len() + packet.ciphertext.len());
        sig_input.extend_from_slice(&packet.nonce);
        sig_input.extend_from_slice(&packet.ciphertext);
        let signature = sign_payload(&id.private_key_hex, &sig_input)?;

        let msg_id = Uuid::new_v4().to_string();
        let cfg = self.get_backend_config();
        if cfg.is_supabase_configured() {
            self.runtime.block_on(async {
                let row = SupabaseMessageRow {
                    id: msg_id.clone(),
                    channel_id: channel_id.clone(),
                    sender_pubkey: id.public_key_hex.clone(),
                    nonce: encode_pg_bytea(&packet.nonce),
                    ciphertext: encode_pg_bytea(&packet.ciphertext),
                    signature: encode_pg_bytea(&signature),
                    display_timestamp: display_timestamp.clone(),
                    erased_by_king_crimson: false,
                    created_at: None,
                };
                self.post_json(&cfg, "/rest/v1/messages", &row, &id.public_key_hex)
                    .await
            })?;
        }

        let msg = ChatMessage {
            id: msg_id,
            channel_id,
            sender_pubkey: id.public_key_hex,
            sender_handle: id.handle,
            sender_badge: id.badge,
            content: display_content,
            created_at_ms: now_ms,
            display_timestamp,
            era_badge,
            erased: false,
        };
        self.store.save_message(&msg)?;
        Ok(msg)
    }

    /// Connect to Supabase Realtime WebSockets and stream live decrypted messages + Stand effects.
    pub fn connect_realtime(
        &self,
        channel_id: String,
        listener: Box<dyn MessageListener>,
    ) -> Result<(), HermitError> {
        self.disconnect_realtime();
        let cfg = self.get_backend_config();
        if !cfg.is_supabase_configured() {
            listener.on_connection_state(false, "Offline / Supabase not configured".into());
            return Ok(());
        }

        let master_key = self.resolve_channel_master_key(&channel_id)?;
        let ws_base = cfg
            .supabase_url
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1);
        let ws_url = format!(
            "{ws_base}/realtime/v1/websocket?apikey={}&vsn=1.0.0",
            cfg.supabase_anon_key
        );

        let (tx, mut rx) = watch::channel(false);
        *self.ws_shutdown.lock().unwrap() = Some(tx);

        let store = self.store.clone();
        let listener: Arc<dyn MessageListener> = Arc::from(listener);

        self.runtime.spawn(async move {
            match connect_async(&ws_url).await {
                Ok((mut ws_stream, _)) => {
                    listener.on_connection_state(true, format!("Connected to #{channel_id}"));

                    let join_payload = serde_json::json!({
                        "topic": format!("realtime:public:messages:channel_id=eq.{channel_id}"),
                        "event": "phx_join",
                        "payload": {
                            "config": {
                                "postgres_changes": [{
                                    "event": "INSERT",
                                    "schema": "public",
                                    "table": "messages",
                                    "filter": format!("channel_id=eq.{channel_id}")
                                }]
                            }
                        },
                        "ref": "1"
                    });
                    if let Err(e) = ws_stream
                        .send(WsMessage::Text(join_payload.to_string().into()))
                        .await
                    {
                        listener.on_error(format!("Realtime join failed: {e}"));
                        return;
                    }

                    let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(25));
                    loop {
                        tokio::select! {
                            _ = rx.changed() => {
                                if *rx.borrow() {
                                    break;
                                }
                            }
                            _ = heartbeat.tick() => {
                                let hb = serde_json::json!({
                                    "topic": "phoenix",
                                    "event": "heartbeat",
                                    "payload": {},
                                    "ref": "hb"
                                });
                                let _ = ws_stream.send(WsMessage::Text(hb.to_string().into())).await;
                            }
                            frame = ws_stream.next() => {
                                match frame {
                                    Some(Ok(WsMessage::Text(txt))) => {
                                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                                            if val.get("event").and_then(|e| e.as_str()) == Some("postgres_changes") {
                                                if let Some(record) = val
                                                    .pointer("/payload/data/record")
                                                    .cloned()
                                                {
                                                    if let Ok(row) = serde_json::from_value::<SupabaseMessageRow>(record) {
                                                        match decode_and_verify_row(&row, &master_key, &store) {
                                                            Ok((msg, maybe_effect)) => {
                                                                listener.on_message(msg);
                                                                if let Some(eff) = maybe_effect {
                                                                    listener.on_stand_effect(eff);
                                                                }
                                                            }
                                                            Err(err) => listener.on_error(err.to_string()),
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Some(Ok(WsMessage::Close(_))) | None => {
                                        listener.on_connection_state(false, "Disconnected".into());
                                        break;
                                    }
                                    Some(Err(e)) => {
                                        listener.on_error(format!("WebSocket error: {e}"));
                                        listener.on_connection_state(false, "Error".into());
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    listener.on_connection_state(false, "Connection failed".into());
                    listener.on_error(format!("Failed to connect Supabase Realtime: {e}"));
                }
            }
        });

        Ok(())
    }

    pub fn disconnect_realtime(&self) {
        if let Some(tx) = self.ws_shutdown.lock().unwrap().take() {
            let _ = tx.send(true);
        }
    }

    pub fn load_history(
        &self,
        channel_id: String,
        limit: u32,
    ) -> Result<Vec<ChatMessage>, HermitError> {
        self.store.load_messages(&channel_id, limit)
    }

    pub fn list_saved_rooms(&self) -> Result<Vec<SavedRoom>, HermitError> {
        self.store.list_saved_rooms()
    }

    pub fn list_room_channels(&self, room_id: String) -> Result<Vec<ChannelInfo>, HermitError> {
        self.store.list_channels_for_room(&room_id)
    }

    pub fn list_all_channels(&self) -> Result<Vec<ChannelInfo>, HermitError> {
        self.store.list_all_channels()
    }

    pub fn set_retention_policy(&self, policy: RetentionPolicy) -> Result<(), HermitError> {
        self.store.set_retention_policy(policy)
    }

    pub fn get_retention_policy(&self) -> Result<RetentionPolicy, HermitError> {
        self.store.get_retention_policy()
    }

    pub fn wipe_local_history(&self) -> Result<(), HermitError> {
        self.store.wipe_all_messages()
    }

    pub fn export_hermit_backup(&self, password: String) -> Result<Vec<u8>, HermitError> {
        let id = self.get_identity();
        backup::export_from_store(&self.store, &id, &password)
    }

    pub fn get_p2p_mesh_config(&self, channel_id: String) -> P2PMeshConfig {
        let cfg = self.get_backend_config();
        let id = self.get_identity();
        P2PMeshConfig {
            channel_id,
            local_pubkey: id.public_key_hex,
            local_handle: id.handle,
            ice_servers: resolve_ice_servers(&cfg.custom_stun_servers),
        }
    }

    /// Connect to Supabase Realtime Broadcast channel (`realtime:webrtc:<channel_id>`)
    /// to signal Unlimited P2P Mesh WebRTC offers, answers, and ICE candidates.
    pub fn connect_webrtc_signaling(
        &self,
        channel_id: String,
        listener: Box<dyn WebRtcSignalListener>,
    ) -> Result<(), HermitError> {
        self.disconnect_webrtc_signaling();
        let cfg = self.get_backend_config();
        if !cfg.is_supabase_configured() {
            listener.on_signaling_state(false, "Supabase not configured for WebRTC signaling".into());
            return Ok(());
        }

        let ws_base = cfg
            .supabase_url
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1);
        let ws_url = format!(
            "{ws_base}/realtime/v1/websocket?apikey={}&vsn=1.0.0",
            cfg.supabase_anon_key
        );

        let id = self.get_identity();
        let join_signal = sign_webrtc_signal(
            WebRtcSignal {
                channel_id: channel_id.clone(),
                from_pubkey: id.public_key_hex.clone(),
                from_handle: id.handle.clone(),
                to_pubkey: None,
                kind: WebRtcSignalKind::Join,
                sdp: None,
                candidate: None,
                sdp_mid: None,
                sdp_m_line_index: None,
                signature_hex: String::new(),
            },
            &id.private_key_hex,
        )?;

        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let (sig_tx, mut sig_rx) = mpsc::unbounded_channel::<WebRtcSignal>();
        *self.rtc_shutdown.lock().unwrap() = Some(shutdown_tx);
        *self.rtc_signal_tx.lock().unwrap() = Some(sig_tx);

        let listener: Arc<dyn WebRtcSignalListener> = Arc::from(listener);
        let topic = format!("realtime:webrtc:{channel_id}");
        let local_pubkey = id.public_key_hex;

        self.runtime.spawn(async move {
            match connect_async(&ws_url).await {
                Ok((mut ws_stream, _)) => {
                    let join_payload = serde_json::json!({
                        "topic": topic,
                        "event": "phx_join",
                        "payload": {
                            "config": {
                                "broadcast": { "self": false }
                            }
                        },
                        "ref": "rtc_join"
                    });
                    if let Err(e) = ws_stream
                        .send(WsMessage::Text(join_payload.to_string().into()))
                        .await
                    {
                        listener.on_error(format!("WebRTC signaling join failed: {e}"));
                        return;
                    }

                    let join_msg = serde_json::json!({
                        "topic": topic,
                        "event": "broadcast",
                        "payload": {
                            "type": "broadcast",
                            "event": "webrtc_signal",
                            "payload": join_signal
                        },
                        "ref": "rtc_announce"
                    });
                    let _ = ws_stream
                        .send(WsMessage::Text(join_msg.to_string().into()))
                        .await;
                    listener.on_signaling_state(true, format!("P2P Mesh ready in {channel_id}"));

                    let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(25));
                    loop {
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() {
                                    break;
                                }
                            }
                            Some(outgoing) = sig_rx.recv() => {
                                let envelope = serde_json::json!({
                                    "topic": topic,
                                    "event": "broadcast",
                                    "payload": {
                                        "type": "broadcast",
                                        "event": "webrtc_signal",
                                        "payload": outgoing
                                    },
                                    "ref": "rtc_sig"
                                });
                                if let Err(e) = ws_stream
                                    .send(WsMessage::Text(envelope.to_string().into()))
                                    .await
                                {
                                    listener.on_error(format!("WebRTC signal send failed: {e}"));
                                }
                            }
                            _ = heartbeat.tick() => {
                                let hb = serde_json::json!({
                                    "topic": "phoenix",
                                    "event": "heartbeat",
                                    "payload": {},
                                    "ref": "rtc_hb"
                                });
                                let _ = ws_stream.send(WsMessage::Text(hb.to_string().into())).await;
                            }
                            frame = ws_stream.next() => {
                                match frame {
                                    Some(Ok(WsMessage::Text(txt))) => {
                                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                                            if val.get("event").and_then(|e| e.as_str()) == Some("broadcast") {
                                                if let Some(sig_val) = val.pointer("/payload/payload").cloned() {
                                                    if let Ok(sig) = serde_json::from_value::<WebRtcSignal>(sig_val) {
                                                        if sig.from_pubkey == local_pubkey {
                                                            continue;
                                                        }
                                                        if let Some(ref target) = sig.to_pubkey {
                                                            if target != &local_pubkey {
                                                                continue;
                                                            }
                                                        }
                                                        match verify_webrtc_signal(&sig) {
                                                            Ok(true) => listener.on_signal(sig),
                                                            Ok(false) => listener.on_error("Rejected forged WebRTC signal".into()),
                                                            Err(e) => listener.on_error(e.to_string()),
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    Some(Ok(WsMessage::Close(_))) | None => {
                                        listener.on_signaling_state(false, "WebRTC signaling disconnected".into());
                                        break;
                                    }
                                    Some(Err(e)) => {
                                        listener.on_error(format!("WebRTC signaling WS error: {e}"));
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    listener.on_signaling_state(false, "WebRTC signaling connection failed".into());
                    listener.on_error(format!("Failed to connect WebRTC signaling: {e}"));
                }
            }
        });

        Ok(())
    }

    pub fn send_webrtc_signal(
        &self,
        channel_id: String,
        to_pubkey: Option<String>,
        kind: WebRtcSignalKind,
        sdp: Option<String>,
        candidate: Option<String>,
        sdp_mid: Option<String>,
        sdp_m_line_index: Option<i32>,
    ) -> Result<(), HermitError> {
        let id = self.get_identity();
        let signed = sign_webrtc_signal(
            WebRtcSignal {
                channel_id,
                from_pubkey: id.public_key_hex,
                from_handle: id.handle,
                to_pubkey,
                kind,
                sdp,
                candidate,
                sdp_mid,
                sdp_m_line_index,
                signature_hex: String::new(),
            },
            &id.private_key_hex,
        )?;
        if let Some(ref tx) = *self.rtc_signal_tx.lock().unwrap() {
            tx.send(signed).map_err(|_| HermitError::Network {
                message: "WebRTC signaling socket is closed".into(),
            })?;
            Ok(())
        } else {
            Err(HermitError::Network {
                message: "WebRTC signaling is not connected".into(),
            })
        }
    }

    pub fn disconnect_webrtc_signaling(&self) {
        if let Some(tx) = self.rtc_shutdown.lock().unwrap().take() {
            let _ = tx.send(true);
        }
        *self.rtc_signal_tx.lock().unwrap() = None;
    }
}

impl HermitClient {
    fn warm_key_cache(&self) -> Result<(), HermitError> {
        let mut cache = self.key_cache.write().unwrap();
        for room in self.store.list_saved_rooms()? {
            if let Ok(key) = decode_master_key(&room.master_key_b64) {
                for ch in self.store.list_channels_for_room(&room.room_id)? {
                    cache.insert(ch.channel_id, key);
                }
            }
        }
        for ch in self.store.list_all_channels()? {
            if let Some(key_b64) = self.store.get_channel_master_key(&ch.channel_id)? {
                if let Ok(key) = decode_master_key(&key_b64) {
                    cache.insert(ch.channel_id, key);
                }
            }
        }
        Ok(())
    }

    fn resolve_channel_master_key(&self, channel_id: &str) -> Result<[u8; 32], HermitError> {
        if let Some(key) = self.key_cache.read().unwrap().get(channel_id).copied() {
            return Ok(key);
        }
        if let Some(key_b64) = self.store.get_channel_master_key(channel_id)? {
            let key = decode_master_key(&key_b64)?;
            self.key_cache
                .write()
                .unwrap()
                .insert(channel_id.to_string(), key);
            return Ok(key);
        }
        Err(HermitError::Crypto {
            message: format!("No E2EE key found locally for channel '{channel_id}'"),
        })
    }

    async fn post_json<T: Serialize + ?Sized>(
        &self,
        cfg: &BackendConfig,
        path: &str,
        body: &T,
        sender_pubkey: &str,
    ) -> Result<(), HermitError> {
        let url = format!("{}{}", cfg.supabase_url, path);
        let resp = apply_supabase_auth(self.http.post(&url), &cfg.supabase_anon_key)
            .header("x-hermit-pubkey", sender_pubkey)
            .header("Prefer", "return=minimal")
            .json(body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(HermitError::Network {
                message: format!("Supabase POST {path} failed ({status}): {text}"),
            });
        }
        Ok(())
    }
}

fn decode_and_verify_row(
    row: &SupabaseMessageRow,
    master_key: &[u8; 32],
    store: &LocalStore,
) -> Result<(ChatMessage, Option<StandEffect>), HermitError> {
    let nonce = decode_pg_bytea(&row.nonce)?;
    let ciphertext = decode_pg_bytea(&row.ciphertext)?;
    let signature = decode_pg_bytea(&row.signature)?;

    let mut sig_input = Vec::with_capacity(nonce.len() + ciphertext.len());
    sig_input.extend_from_slice(&nonce);
    sig_input.extend_from_slice(&ciphertext);
    if !verify_payload_signature(&row.sender_pubkey, &sig_input, &signature)? {
        return Err(HermitError::Unauthorized {
            message: "Message Ed25519 signature verification failed".into(),
        });
    }

    let plaintext = decrypt_for_channel(master_key, &row.channel_id, &nonce, &ciphertext)?;
    let wire: WireEnvelope = serde_json::from_slice(&plaintext)?;

    let mut stand_effect: Option<StandEffect> = None;
    if let Some(ref envelope) = wire.signed_command {
        verify_and_authorize_command(envelope, RoomRole::Owner, false, None)?;
        stand_effect = match &envelope.command {
            SlashCommand::ZaWarudo => Some(StandEffect::ZaWarudo {
                duration_seconds: 5,
                channel_id: row.channel_id.clone(),
                invoked_by: wire.sender_handle.clone(),
            }),
            SlashCommand::KingCrimson { count } => {
                let erased_ids = store.mark_last_n_erased(&row.channel_id, *count)?;
                Some(StandEffect::KingCrimson {
                    erased_count: *count,
                    erased_message_ids: erased_ids,
                    channel_id: row.channel_id.clone(),
                })
            }
            SlashCommand::Menacing => Some(StandEffect::Menacing {
                channel_id: row.channel_id.clone(),
                duration_seconds: 6,
            }),
            SlashCommand::TimeTravel { date, message } => Some(StandEffect::TimeTravel {
                date: date.clone(),
                era_badge: format_era_badge(date)?,
                message: message.clone(),
                channel_id: row.channel_id.clone(),
            }),
            _ => None,
        };
    }

    let badge = resolve_badge(&row.sender_pubkey, RoomRole::Member);
    let msg = ChatMessage {
        id: row.id.clone(),
        channel_id: row.channel_id.clone(),
        sender_pubkey: row.sender_pubkey.clone(),
        sender_handle: wire.sender_handle,
        sender_badge: badge,
        content: wire.content,
        created_at_ms: Utc::now().timestamp_millis(),
        display_timestamp: wire.display_timestamp.or_else(|| row.display_timestamp.clone()),
        era_badge: wire.era_badge,
        erased: row.erased_by_king_crimson,
    };
    store.save_message(&msg)?;
    Ok((msg, stand_effect))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_client_room_message_and_backup_flow() {
        let defaults = default_backend_config();
        assert!(!defaults.supabase_url.is_empty());
        assert!(!defaults.supabase_anon_key.is_empty());

        let offline_cfg = BackendConfig {
            supabase_url: String::new(),
            supabase_anon_key: String::new(),
            custom_stun_servers: Vec::new(),
        };

        let dir = std::env::temp_dir().join(format!("hermit_test_{}.db", Uuid::new_v4()));
        let db_path = dir.to_string_lossy().to_string();

        let client =
            HermitClient::new(db_path.clone(), "Joseph".into(), Some(offline_cfg.clone())).unwrap();
        let created = client.create_room("Speedwagon Foundation".into()).unwrap();
        assert_eq!(created.channels.len(), 2);

        let text_ch = &created.channels[0];
        let sent = client
            .send_message(text_ch.channel_id.clone(), "Hermit Purple!".into())
            .unwrap();
        assert_eq!(sent.content, "Hermit Purple!");

        let history = client.load_history(text_ch.channel_id.clone(), 50).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].content, "Hermit Purple!");

        let archive = client.export_hermit_backup("hunter2".into()).unwrap();

        let dir2 = std::env::temp_dir().join(format!("hermit_test_restore_{}.db", Uuid::new_v4()));
        let restored = HermitClient::restore_from_backup(
            dir2.to_string_lossy().to_string(),
            archive,
            "hunter2".into(),
            Some(offline_cfg),
        )
        .unwrap();
        assert_eq!(restored.get_identity(), client.get_identity());
        assert_eq!(
            restored.load_history(text_ch.channel_id.clone(), 50).unwrap().len(),
            1
        );

        let _ = std::fs::remove_file(dir);
        let _ = std::fs::remove_file(dir2);
    }
}
