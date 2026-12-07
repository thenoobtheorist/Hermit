use serde::{Deserialize, Serialize};

use crate::error::HermitError;
use crate::identity::{
    is_creator_pubkey_against, sign_payload, verify_payload_signature, RoomRole, APP_CREATOR_PUBKEY,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SlashCommand {
    Poll { question: String, options: Vec<String> },
    Purge { count: u32 },
    Slowmode { seconds: u32 },
    Mute { target_handle: String, duration_seconds: u64 },
    Ban { target_handle: String },
    ZaWarudo,
    KingCrimson { count: u32 },
    Menacing,
    TimeTravel { date: String, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum StandEffect {
    ZaWarudo {
        duration_seconds: u32,
        channel_id: String,
        invoked_by: String,
    },
    KingCrimson {
        erased_count: u32,
        erased_message_ids: Vec<String>,
        channel_id: String,
    },
    Menacing {
        channel_id: String,
        duration_seconds: u32,
    },
    TimeTravel {
        date: String,
        era_badge: String,
        message: String,
        channel_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct SignedCommandEnvelope {
    pub command: SlashCommand,
    pub room_id: String,
    pub channel_id: String,
    pub issued_at_ms: i64,
    pub issuer_pubkey: String,
    pub signature_hex: String,
}

impl SlashCommand {
    pub fn is_stand_power(&self) -> bool {
        matches!(
            self,
            SlashCommand::ZaWarudo
                | SlashCommand::KingCrimson { .. }
                | SlashCommand::Menacing
                | SlashCommand::TimeTravel { .. }
        )
    }

    pub fn is_moderation(&self) -> bool {
        matches!(
            self,
            SlashCommand::Purge { .. }
                | SlashCommand::Slowmode { .. }
                | SlashCommand::Mute { .. }
                | SlashCommand::Ban { .. }
        )
    }
}

/// Format a `YYYY-MM-DD` date into a human-friendly era badge for `/timetravel`.
pub fn format_era_badge(date: &str) -> Result<String, HermitError> {
    let parts: Vec<&str> = date.trim().split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return Err(HermitError::InvalidInput {
            message: "Time travel date must be YYYY-MM-DD (e.g. 0001-01-01 or 5000-01-01)".into(),
        });
    }
    let year: u32 = parts[0].parse().map_err(|_| HermitError::InvalidInput {
        message: "Invalid year in YYYY-MM-DD".into(),
    })?;
    let month: u32 = parts[1].parse().map_err(|_| HermitError::InvalidInput {
        message: "Invalid month in YYYY-MM-DD".into(),
    })?;
    let day: u32 = parts[2].parse().map_err(|_| HermitError::InvalidInput {
        message: "Invalid day in YYYY-MM-DD".into(),
    })?;
    if year == 0 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(HermitError::InvalidInput {
            message: "Date out of valid calendar bounds (0001-01-01..=9999-12-31)".into(),
        });
    }

    let badge = if year <= 500 {
        format!("{year} AD · ANCIENT ERA")
    } else if year <= 1500 {
        format!("{year} AD · MEDIEVAL ERA")
    } else if year < 2000 {
        format!("{year} AD · RETRO ERA")
    } else if year <= 2100 {
        format!("{year} AD · PRESENT ERA")
    } else {
        format!("{year} AD · FAR FUTURE")
    };
    Ok(badge)
}

/// Parse user chat input into an optional `SlashCommand`.
/// Returns `Ok(None)` for ordinary non-command messages.
#[uniffi::export]
pub fn parse_slash_command(input: String) -> Result<Option<SlashCommand>, HermitError> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') {
        return Ok(None);
    }

    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();

    match cmd {
        "/poll" => {
            // Supports `/poll Question | Option A | Option B` or `/poll Question`
            let segments: Vec<String> = rest
                .split('|')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let question = segments.first().cloned().ok_or_else(|| HermitError::InvalidInput {
                message: "Usage: /poll Question | Option 1 | Option 2".into(),
            })?;
            let options = if segments.len() >= 2 {
                segments[1..].to_vec()
            } else {
                vec!["Yes".into(), "No".into()]
            };
            Ok(Some(SlashCommand::Poll { question, options }))
        }
        "/purge" => {
            let count: u32 = if rest.is_empty() {
                10
            } else {
                rest.parse().map_err(|_| HermitError::InvalidInput {
                    message: "Usage: /purge <count>".into(),
                })?
            };
            Ok(Some(SlashCommand::Purge {
                count: count.clamp(1, 200),
            }))
        }
        "/slowmode" => {
            let seconds: u32 = rest.parse().map_err(|_| HermitError::InvalidInput {
                message: "Usage: /slowmode <seconds>".into(),
            })?;
            Ok(Some(SlashCommand::Slowmode {
                seconds: seconds.min(21600),
            }))
        }
        "/mute" => {
            let mut args = rest.split_whitespace();
            let target_handle = args
                .next()
                .ok_or_else(|| HermitError::InvalidInput {
                    message: "Usage: /mute <username#tag> [seconds]".into(),
                })?
                .to_lowercase();
            let duration_seconds: u64 = args
                .next()
                .map(|s| s.parse().unwrap_or(300))
                .unwrap_or(300);
            Ok(Some(SlashCommand::Mute {
                target_handle,
                duration_seconds,
            }))
        }
        "/ban" => {
            let target_handle = rest
                .split_whitespace()
                .next()
                .ok_or_else(|| HermitError::InvalidInput {
                    message: "Usage: /ban <username#tag>".into(),
                })?
                .to_lowercase();
            Ok(Some(SlashCommand::Ban { target_handle }))
        }
        "/za-warudo" => Ok(Some(SlashCommand::ZaWarudo)),
        "/king-crimson" => {
            let count: u32 = if rest.is_empty() {
                5
            } else {
                rest.parse().map_err(|_| HermitError::InvalidInput {
                    message: "Usage: /king-crimson [count]".into(),
                })?
            };
            Ok(Some(SlashCommand::KingCrimson {
                count: count.clamp(1, 50),
            }))
        }
        "/menacing" => Ok(Some(SlashCommand::Menacing)),
        "/timetravel" => {
            let mut args = rest.splitn(2, char::is_whitespace);
            let date = args
                .next()
                .filter(|d| !d.is_empty())
                .ok_or_else(|| HermitError::InvalidInput {
                    message: "Usage: /timetravel <YYYY-MM-DD> <message>".into(),
                })?
                .to_string();
            let message = args
                .next()
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty())
                .ok_or_else(|| HermitError::InvalidInput {
                    message: "Usage: /timetravel <YYYY-MM-DD> <message>".into(),
                })?;
            // Validate date format immediately
            let _ = format_era_badge(&date)?;
            Ok(Some(SlashCommand::TimeTravel { date, message }))
        }
        _ => Err(HermitError::InvalidInput {
            message: format!("Unknown slash command '{cmd}'"),
        }),
    }
}

fn canonical_command_bytes(
    command: &SlashCommand,
    room_id: &str,
    channel_id: &str,
    issued_at_ms: i64,
) -> Result<Vec<u8>, HermitError> {
    let cmd_json = serde_json::to_string(command)?;
    Ok(format!("hermit-cmd:v1:{room_id}:{channel_id}:{issued_at_ms}:{cmd_json}").into_bytes())
}

/// Sign a slash command with the issuer's Ed25519 private key.
pub fn sign_command(
    command: SlashCommand,
    room_id: String,
    channel_id: String,
    issued_at_ms: i64,
    issuer_pubkey: String,
    issuer_privkey_hex: &str,
) -> Result<SignedCommandEnvelope, HermitError> {
    let bytes = canonical_command_bytes(&command, &room_id, &channel_id, issued_at_ms)?;
    let sig = sign_payload(issuer_privkey_hex, &bytes)?;
    Ok(SignedCommandEnvelope {
        command,
        room_id,
        channel_id,
        issued_at_ms,
        issuer_pubkey,
        signature_hex: hex::encode(sig),
    })
}

/// Enforce Creator Immunity: nobody can mute, kick, or ban `APP_CREATOR_PUBKEY`.
pub fn check_moderation_target_allowed(target_pubkey: &str) -> Result<(), HermitError> {
    check_moderation_target_allowed_with_creator(target_pubkey, APP_CREATOR_PUBKEY)
}

pub(crate) fn check_moderation_target_allowed_with_creator(
    target_pubkey: &str,
    creator_pubkey_hex: &str,
) -> Result<(), HermitError> {
    if is_creator_pubkey_against(target_pubkey, creator_pubkey_hex) {
        return Err(HermitError::CreatorImmunity {
            message: "Creator (#0001) has absolute immunity and cannot be muted, kicked, or banned"
                .into(),
        });
    }
    Ok(())
}

/// Check whether a fun command (e.g. `/poll`) is allowed in a room.
/// `APP_CREATOR_PUBKEY` bypasses all room-level `disable_fun_commands` toggles everywhere.
pub fn is_fun_command_allowed(sender_pubkey: &str, room_disable_fun_commands: bool) -> bool {
    is_fun_command_allowed_with_creator(sender_pubkey, room_disable_fun_commands, APP_CREATOR_PUBKEY)
}

pub(crate) fn is_fun_command_allowed_with_creator(
    sender_pubkey: &str,
    room_disable_fun_commands: bool,
    creator_pubkey_hex: &str,
) -> bool {
    if is_creator_pubkey_against(sender_pubkey, creator_pubkey_hex) {
        return true;
    }
    !room_disable_fun_commands
}

/// Verify Ed25519 signature and authorization rules for a `SignedCommandEnvelope`.
pub fn verify_and_authorize_command(
    envelope: &SignedCommandEnvelope,
    issuer_role: RoomRole,
    room_disable_fun_commands: bool,
    target_pubkey: Option<&str>,
) -> Result<(), HermitError> {
    verify_and_authorize_command_with_creator(
        envelope,
        issuer_role,
        room_disable_fun_commands,
        target_pubkey,
        APP_CREATOR_PUBKEY,
    )
}

pub(crate) fn verify_and_authorize_command_with_creator(
    envelope: &SignedCommandEnvelope,
    issuer_role: RoomRole,
    room_disable_fun_commands: bool,
    target_pubkey: Option<&str>,
    creator_pubkey_hex: &str,
) -> Result<(), HermitError> {
    let bytes = canonical_command_bytes(
        &envelope.command,
        &envelope.room_id,
        &envelope.channel_id,
        envelope.issued_at_ms,
    )?;
    let sig_bytes = hex::decode(envelope.signature_hex.trim()).map_err(|e| HermitError::Crypto {
        message: format!("Invalid command signature hex: {e}"),
    })?;
    let valid = verify_payload_signature(&envelope.issuer_pubkey, &bytes, &sig_bytes)?;
    if !valid {
        return Err(HermitError::Unauthorized {
            message: "Invalid Ed25519 signature on slash command".into(),
        });
    }

    let is_creator = is_creator_pubkey_against(&envelope.issuer_pubkey, creator_pubkey_hex);

    if envelope.command.is_stand_power() && !is_creator {
        return Err(HermitError::Unauthorized {
            message: "Stand commands are exclusively reserved for APP_CREATOR_PUBKEY (#0001)"
                .into(),
        });
    }

    if envelope.command.is_moderation() {
        if !is_creator && !matches!(issuer_role, RoomRole::Owner | RoomRole::Moderator) {
            return Err(HermitError::Unauthorized {
                message: "Moderation commands require Owner or Moderator role".into(),
            });
        }
        if let Some(target_pk) = target_pubkey {
            check_moderation_target_allowed_with_creator(target_pk, creator_pubkey_hex)?;
        }
    }

    if matches!(envelope.command, SlashCommand::Poll { .. })
        && !is_fun_command_allowed_with_creator(
            &envelope.issuer_pubkey,
            room_disable_fun_commands,
            creator_pubkey_hex,
        )
    {
        return Err(HermitError::Unauthorized {
            message: "Fun commands are disabled in this room".into(),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;
    use rand::rngs::OsRng;

    #[test]
    fn parses_all_slash_and_stand_commands() {
        assert_eq!(
            parse_slash_command("/poll Best Stand? | Hermit Purple | Star Platinum".into()).unwrap(),
            Some(SlashCommand::Poll {
                question: "Best Stand?".into(),
                options: vec!["Hermit Purple".into(), "Star Platinum".into()]
            })
        );
        assert_eq!(
            parse_slash_command("/za-warudo".into()).unwrap(),
            Some(SlashCommand::ZaWarudo)
        );
        assert_eq!(
            parse_slash_command("/king-crimson 7".into()).unwrap(),
            Some(SlashCommand::KingCrimson { count: 7 })
        );
        assert_eq!(
            parse_slash_command("/menacing".into()).unwrap(),
            Some(SlashCommand::Menacing)
        );
        assert_eq!(
            parse_slash_command("/timetravel 0001-01-01 Hello from 1 AD".into()).unwrap(),
            Some(SlashCommand::TimeTravel {
                date: "0001-01-01".into(),
                message: "Hello from 1 AD".into()
            })
        );
        assert_eq!(format_era_badge("0001-01-01").unwrap(), "1 AD · ANCIENT ERA");
        assert_eq!(format_era_badge("5000-01-01").unwrap(), "5000 AD · FAR FUTURE");
    }

    #[test]
    fn stand_commands_require_creator_signature_and_creator_is_immune() {
        let creator_sk = SigningKey::generate(&mut OsRng);
        let creator_pk_hex = hex::encode(creator_sk.verifying_key().to_bytes());
        let creator_sk_hex = hex::encode(creator_sk.to_bytes());

        let owner_sk = SigningKey::generate(&mut OsRng);
        let owner_pk_hex = hex::encode(owner_sk.verifying_key().to_bytes());
        let owner_sk_hex = hex::encode(owner_sk.to_bytes());

        // Creator can invoke /za-warudo even as a regular member
        let creator_cmd = sign_command(
            SlashCommand::ZaWarudo,
            "room-1".into(),
            "ch-1".into(),
            1700000000000,
            creator_pk_hex.clone(),
            &creator_sk_hex,
        )
        .unwrap();
        verify_and_authorize_command_with_creator(
            &creator_cmd,
            RoomRole::Member,
            true,
            None,
            &creator_pk_hex,
        )
        .unwrap();

        // Room Owner CANNOT invoke /za-warudo
        let owner_stand_cmd = sign_command(
            SlashCommand::ZaWarudo,
            "room-1".into(),
            "ch-1".into(),
            1700000000000,
            owner_pk_hex.clone(),
            &owner_sk_hex,
        )
        .unwrap();
        assert!(verify_and_authorize_command_with_creator(
            &owner_stand_cmd,
            RoomRole::Owner,
            false,
            None,
            &creator_pk_hex,
        )
        .is_err());

        // Room Owner CANNOT ban Creator (Creator Immunity)
        let owner_ban_creator = sign_command(
            SlashCommand::Ban {
                target_handle: "thenoobtheorist#0001".into(),
            },
            "room-1".into(),
            "ch-1".into(),
            1700000000000,
            owner_pk_hex.clone(),
            &owner_sk_hex,
        )
        .unwrap();
        let res = verify_and_authorize_command_with_creator(
            &owner_ban_creator,
            RoomRole::Owner,
            false,
            Some(&creator_pk_hex),
            &creator_pk_hex,
        );
        assert!(matches!(res, Err(HermitError::CreatorImmunity { .. })));

        // Creator bypasses room-level disable_fun_commands toggle
        let creator_poll = sign_command(
            SlashCommand::Poll {
                question: "Override?".into(),
                options: vec!["Yes".into()],
            },
            "room-1".into(),
            "ch-1".into(),
            1700000000000,
            creator_pk_hex.clone(),
            &creator_sk_hex,
        )
        .unwrap();
        verify_and_authorize_command_with_creator(
            &creator_poll,
            RoomRole::Member,
            true,
            None,
            &creator_pk_hex,
        )
        .unwrap();

        // Regular member blocked when disable_fun_commands == true
        let member_poll = sign_command(
            SlashCommand::Poll {
                question: "Blocked?".into(),
                options: vec!["Yes".into()],
            },
            "room-1".into(),
            "ch-1".into(),
            1700000000000,
            owner_pk_hex,
            &owner_sk_hex,
        )
        .unwrap();
        assert!(verify_and_authorize_command_with_creator(
            &member_poll,
            RoomRole::Member,
            true,
            None,
            &creator_pk_hex,
        )
        .is_err());
    }
}
