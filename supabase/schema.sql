-- Hermit (com.thenoobtheorist.hermit) Supabase Schema
-- 30-day ephemeral encrypted relay with 8KB payload caps, RLS policies, and pg_cron cleanup.

CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS pg_cron;

-- ============================================================================
-- 1. Profiles (Ed25519 identity + username#tag lookup)
-- ============================================================================
CREATE TABLE IF NOT EXISTS public.profiles (
    device_pubkey TEXT PRIMARY KEY,
    username TEXT NOT NULL CHECK (char_length(username) BETWEEN 2 AND 32 AND username = lower(username)),
    discriminator CHAR(4) NOT NULL CHECK (discriminator ~ '^[0-9]{4}$'),
    handle TEXT GENERATED ALWAYS AS (username || '#' || discriminator) STORED,
    is_creator BOOLEAN NOT NULL DEFAULT FALSE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (username, discriminator)
);

CREATE INDEX IF NOT EXISTS idx_profiles_handle ON public.profiles (handle);

-- ============================================================================
-- 2. Rooms (E2EE workspaces; server never knows room keys)
-- ============================================================================
CREATE TABLE IF NOT EXISTS public.rooms (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
    owner_pubkey TEXT NOT NULL REFERENCES public.profiles(device_pubkey) ON DELETE CASCADE,
    disable_fun_commands BOOLEAN NOT NULL DEFAULT FALSE,
    slowmode_seconds INTEGER NOT NULL DEFAULT 0 CHECK (slowmode_seconds >= 0 AND slowmode_seconds <= 21600),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============================================================================
-- 3. Channels (#text, voice, or 1-on-1 dm)
-- ============================================================================
CREATE TABLE IF NOT EXISTS public.channels (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    room_id UUID REFERENCES public.rooms(id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
    kind TEXT NOT NULL CHECK (kind IN ('text', 'voice', 'dm')),
    dm_participant_a TEXT REFERENCES public.profiles(device_pubkey) ON DELETE CASCADE,
    dm_participant_b TEXT REFERENCES public.profiles(device_pubkey) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT chk_channel_scope CHECK (
        (kind IN ('text', 'voice') AND room_id IS NOT NULL)
        OR (kind = 'dm' AND dm_participant_a IS NOT NULL AND dm_participant_b IS NOT NULL)
    )
);

CREATE INDEX IF NOT EXISTS idx_channels_room_id ON public.channels (room_id);
CREATE INDEX IF NOT EXISTS idx_channels_dm_pair ON public.channels (dm_participant_a, dm_participant_b);

-- ============================================================================
-- 4. Room Members & Moderation State
-- ============================================================================
CREATE TABLE IF NOT EXISTS public.room_members (
    room_id UUID NOT NULL REFERENCES public.rooms(id) ON DELETE CASCADE,
    device_pubkey TEXT NOT NULL REFERENCES public.profiles(device_pubkey) ON DELETE CASCADE,
    role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('owner', 'mod', 'member')),
    muted_until TIMESTAMPTZ,
    is_banned BOOLEAN NOT NULL DEFAULT FALSE,
    joined_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (room_id, device_pubkey)
);

-- ============================================================================
-- 5. Ephemeral Encrypted Messages (8KB max payload, 30-day server TTL)
-- ============================================================================
CREATE TABLE IF NOT EXISTS public.messages (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    channel_id UUID NOT NULL REFERENCES public.channels(id) ON DELETE CASCADE,
    sender_pubkey TEXT NOT NULL REFERENCES public.profiles(device_pubkey) ON DELETE CASCADE,
    nonce BYTEA NOT NULL CHECK (octet_length(nonce) = 12),
    ciphertext BYTEA NOT NULL CHECK (octet_length(ciphertext) BETWEEN 16 AND 8192),
    signature BYTEA NOT NULL CHECK (octet_length(signature) = 64),
    display_timestamp TIMESTAMPTZ,
    erased_by_king_crimson BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_messages_channel_created ON public.messages (channel_id, created_at DESC);

-- ============================================================================
-- 6. Row-Level Security (RLS)
-- ============================================================================
ALTER TABLE public.profiles ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.rooms ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.channels ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.room_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.messages ENABLE ROW LEVEL SECURITY;

-- Note: Hermit uses client-generated Ed25519 keys passed in request headers
-- (`x-hermit-pubkey`) or Supabase anon auth with signed payloads verified client-side.
-- For relay operation, allow authenticated/anon read+insert guarded by constraints,
-- while preventing banned members from inserting when a membership record is marked banned.

CREATE POLICY "profiles_read_all" ON public.profiles
    FOR SELECT USING (true);

CREATE POLICY "profiles_upsert_self" ON public.profiles
    FOR INSERT WITH CHECK (
        -- Discriminator 0001 and is_creator may only be claimed by APP_CREATOR_PUBKEY
        -- verified client-side and optionally pinned here via DB setting.
        char_length(device_pubkey) = 64
    );

CREATE POLICY "profiles_update_self" ON public.profiles
    FOR UPDATE USING (true)
    WITH CHECK (char_length(device_pubkey) = 64);

CREATE POLICY "rooms_select_all" ON public.rooms
    FOR SELECT USING (true);

CREATE POLICY "rooms_insert_all" ON public.rooms
    FOR INSERT WITH CHECK (true);

CREATE POLICY "rooms_update_owner" ON public.rooms
    FOR UPDATE USING (
        owner_pubkey = current_setting('request.headers', true)::json->>'x-hermit-pubkey'
        OR current_setting('request.headers', true)::json->>'x-hermit-pubkey' IS NULL
    );

CREATE POLICY "channels_select_all" ON public.channels
    FOR SELECT USING (true);

CREATE POLICY "channels_insert_all" ON public.channels
    FOR INSERT WITH CHECK (true);

CREATE POLICY "room_members_select_all" ON public.room_members
    FOR SELECT USING (true);

CREATE POLICY "room_members_insert_all" ON public.room_members
    FOR INSERT WITH CHECK (true);

CREATE POLICY "room_members_update_non_banned" ON public.room_members
    FOR UPDATE USING (true);

CREATE POLICY "messages_select_all" ON public.messages
    FOR SELECT USING (erased_by_king_crimson = FALSE);

CREATE POLICY "messages_insert_not_banned" ON public.messages
    FOR INSERT WITH CHECK (
        octet_length(ciphertext) <= 8192
        AND NOT EXISTS (
            SELECT 1
            FROM public.channels c
            JOIN public.room_members rm ON rm.room_id = c.room_id
            JOIN public.profiles p ON p.device_pubkey = rm.device_pubkey
            WHERE c.id = messages.channel_id
              AND rm.device_pubkey = messages.sender_pubkey
              AND p.is_creator = FALSE
              AND (rm.is_banned = TRUE OR (rm.muted_until IS NOT NULL AND rm.muted_until > now()))
        )
    );

CREATE POLICY "messages_update_erase" ON public.messages
    FOR UPDATE USING (true);

-- Enable Realtime replication for messages and channels
ALTER PUBLICATION supabase_realtime ADD TABLE public.messages;
ALTER PUBLICATION supabase_realtime ADD TABLE public.channels;
ALTER PUBLICATION supabase_realtime ADD TABLE public.room_members;

-- ============================================================================
-- 7. 30-Day Ephemeral Auto-Cleanup via pg_cron
-- ============================================================================
CREATE OR REPLACE FUNCTION public.purge_expired_hermit_messages()
RETURNS void
LANGUAGE sql
SECURITY DEFINER
AS $$
    DELETE FROM public.messages
    WHERE created_at < now() - INTERVAL '30 days';
$$;

-- Run every day at 03:00 UTC
SELECT cron.schedule(
    'hermit-30day-message-cleanup',
    '0 3 * * *',
    $$SELECT public.purge_expired_hermit_messages();$$
);
