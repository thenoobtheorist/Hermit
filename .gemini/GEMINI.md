# Hermit (`com.thenoobtheorist.hermit`) — Architecture & Guardrails

> **STRICT PROJECT RULES:** All future sessions, contributors, and AI agents working in this repository MUST follow these rules without exception.

## 1. Core Philosophy & Hard Rules
- **Zero WebViews / Zero Electron / Zero HTML/CSS/JS** in any platform UI (`macos/`, `android/`, `windows/`, `linux/`). All UIs must be 100% native.
- **No Matrix SDK & No LiveKit:** Do **NOT** use `matrix-rust-sdk` or LiveKit.
- **Backend Architecture:** Use a lightweight async Rust client (`tokio`, `reqwest`, `tokio-tungstenite`) connecting to **Supabase** (Postgres + Realtime WebSockets) as a 30-day ephemeral encrypted relay, paired with **Unlimited P2P Mesh WebRTC** signaled over Supabase Realtime Broadcast channels using **Google free STUN servers** (`stun.l.google.com:19302`, `stun1..4.l.google.com:19302`) and native platform WebRTC libraries.
- **Compile-Time & Runtime Config:** Store default Supabase credentials in `.env` (gitignored), loaded by `hermit-core/build.rs` into `option_env!("HERMIT_SUPABASE_URL")` and `option_env!("HERMIT_SUPABASE_ANON_KEY")`, with a runtime `BackendConfig` override in Settings for self-hosters.
- **Single Shared Core:** `hermit-core/` owns 100% of networking, cryptography, local SQLite storage, `.hermit` encrypted backups, P2P Mesh WebRTC signaling/ICE config, and slash-command/bot parsing, exposed to native shells via **UniFFI (`uniffi = "0.28"`)**.

## 2. Monorepo Structure
- `hermit-core/` — Shared Rust library (`cdylib`, `staticlib`, `lib`) exposed via UniFFI `0.28`.
- `macos/` — Native **Swift + SwiftUI** macOS app (Phase 1 target).
- `android/` — Native **Kotlin + Jetpack Compose** Android app (Phase 1 target).
- `windows/` — Placeholder for Phase 2 native shell (WinUI 3 / C++ or Rust/Win32).
- `linux/` — Placeholder for Phase 2 native shell (GTK4 / Libadwaita).
- `assets/badges/` — Custom vector SVG assets (`creator_hammer.svg`).
- `supabase/` — Postgres schema, RLS policies, payload caps, and 30-day `pg_cron` auto-cleanup.
- `.github/workflows/build.yml` — CI workflow for `cargo test`, UniFFI bindings, Android `.apk` signing, and macOS `aarch64-apple-darwin` builds.

## 3. Cryptography & Identity Invariants
- **Identity:** Ed25519 device keypairs (`ed25519-dalek`). Handles formatted as `username#tag` (`username` lowercased, 4-digit tag from first 2 bytes of `device_pubkey` mapped to `0002..=9999`).
- **Creator Badge (`#0001`):** Discriminator `0001` and `UserBadge::Creator` are reserved exclusively for `APP_CREATOR_PUBKEY`. Never grant `#0001` or `Creator` via display name, handle string, or unverified metadata.
- **Zero-Leak E2EE:** Invite links use `hermit://join?room=<uuid>&key=<base64url_32byte_key>`. Per-channel keys are derived via `BLAKE3(master_key || channel_id)`. Messages are encrypted client-side with `ChaCha20-Poly1305` and random 12-byte nonces. Server never sees plaintext or keys.
- **Signed WebRTC Signaling:** Every P2P Mesh WebRTC `Join`/`Leave`/`Offer`/`Answer`/`IceCandidate` broadcast over Supabase Realtime is signed with Ed25519 and verified before establishing peer connections.
- **Local History & Backups:** Local SQLite (`rusqlite` bundled) retains offline history (`Forever` / `30 Days` / `Off`) while Supabase auto-purges messages older than 30 days. `.hermit` backups use `Argon2id` + `ChaCha20-Poly1305`.

## 4. Creator Immunity & Stand Powers
- `APP_CREATOR_PUBKEY` cannot be muted, kicked, or banned by any room owner or moderator.
- `APP_CREATOR_PUBKEY` bypasses all room-level "disable fun commands" toggles.
- Creator-only Stand commands (`/za-warudo`, `/king-crimson`, `/menacing`, `/timetravel`) MUST verify an Ed25519 signature from `APP_CREATOR_PUBKEY` before execution on any client.

## 5. Platform-Native UI Direction (No Cross-Platform Clones)
Each platform MUST feel 100% native to its own OS, unified only by **Hermit Purple (`#8B5CF6`)**, dark-mode craftsmanship, and our upright **Hammer-on-Purple-Cube `#0001` Creator badge**:
- **macOS (`macos/` — Tahoe / Liquid Glass Craft):** Translucent `NavigationSplitView` with `.ultraThinMaterial`, native `.toolbar` controls, `Cmd+K` spotlight quick-switcher, native context menus (`NSMenu`), `SF Pro` + `SF Mono`, and SwiftUI `TimelineView`/`Canvas` Stand animations.
- **Android (`android/` — Material 3 Expressive):** True Material 3 `ModalNavigationDrawer`, pill-shaped navigation bars, bouncy spring physics on message cards, swipe-to-reply gestures, native Android share sheet for `hermit://join`, and `Inter` + `JetBrains Mono` typography.
- **Windows (`windows/` — Fluent Mica):** Native Mica/Acrylic backdrop, `1px` Fluent reveal borders, `Segoe UI Variable` + `Cascadia Mono`, native Windows toast notifications.
- **Linux (`linux/` — GNOME Libadwaita / GTK4):** Native `AdwNavigationSplitView`, `AdwHeaderBar`, crisp flat dark surfaces (`#1E1E1E` / `#242424`), `Cantarell` + `JetBrains Mono`, PipeWire audio device pickers.
