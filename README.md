# Hermit (`com.thenoobtheorist.hermit`)

Lightweight, zero-Electron, cross-platform group chat and native P2P Mesh WebRTC voice/video client powered by a shared Rust core (`hermit-core`) and truly native platform shells.

## Monorepo Layout
- [`hermit-core/`](hermit-core/) — Shared Rust library exposed via UniFFI `0.28` (Ed25519 identity, ChaCha20-Poly1305/BLAKE3 E2EE, Supabase REST + Realtime WebSockets, bundled SQLite history, Argon2id `.hermit` backups, Supabase-signaled P2P Mesh WebRTC with Google free STUN servers, slash commands & Creator Stand powers).
- [`macos/`](macos/) — Native Swift + SwiftUI macOS app (Phase 1).
- [`android/`](android/) — Native Kotlin + Jetpack Compose Android app (Phase 1).
- [`windows/`](windows/) & [`linux/`](linux/) — Phase 2 native shell placeholders.
- [`assets/badges/creator_hammer.svg`](assets/badges/creator_hammer.svg) — Custom vector badge for `#0001` Creator.
- [`supabase/schema.sql`](supabase/schema.sql) — Postgres schema, RLS policies, 8KB cap, and 30-day `pg_cron` cleanup.
- [`.gemini/GEMINI.md`](.gemini/GEMINI.md) — Strict architecture guardrails.

## Configuration (`.env`)
- Copy [`.env.example`](.env.example) to `.env` (gitignored) and set `HERMIT_SUPABASE_URL` and `HERMIT_SUPABASE_ANON_KEY`.
- `hermit-core/build.rs` reads `.env` at compile time so `option_env!()` embeds the defaults cleanly, while Settings in macOS & Android allow custom self-hoster overrides at runtime.

## Setting Up Your Creator Public Key (`#0001`)
1. Run `cargo test print_my_creator_keypair -- --nocapture` inside `hermit-core/`.
2. Copy the printed hex public key into `APP_CREATOR_PUBKEY` in `hermit-core/src/identity.rs`.
3. Keep the generated private key hex safe (or import it into your device `.hermit` backup).
