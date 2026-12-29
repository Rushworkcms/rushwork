create table known_devices (
    id uuid primary key,
    user_id uuid not null references users on delete cascade,
    token_hash bytea not null unique check (octet_length(token_hash) = 32),
    -- This device's own allowance, so guesses from elsewhere cannot lock its owner out.
    failures integer not null default 0,
    first_seen_at timestamptz not null default now(),
    last_seen_at timestamptz not null default now()
);
create index known_devices_user on known_devices (user_id);
grant select, insert, update, delete on known_devices to rushwork_app;

create table sessions (
    id uuid primary key,
    user_id uuid not null references users on delete cascade,
    token_hash bytea not null unique check (octet_length(token_hash) = 32),
    security_version integer not null,
    device_id uuid references known_devices on delete set null,
    device_label text not null check (char_length(device_label) <= 60),
    address inet not null,
    created_at timestamptz not null default now(),
    last_seen_at timestamptz not null default now(),
    idle_ends_at timestamptz not null,
    ends_at timestamptz not null,
    ended_at timestamptz
);
create index sessions_open on sessions (user_id) where ended_at is null;
create index sessions_device on sessions (device_id);
create index sessions_expiry on sessions (ends_at);
grant select, insert, update, delete on sessions to rushwork_app;

-- Keyed by a hash that needs the signing key, so typed addresses are never stored and unknown ones count the same way.
create table sign_in_failures (
    email_hash bytea primary key check (octet_length(email_hash) = 32),
    count integer not null,
    paused_until timestamptz,
    last_at timestamptz not null default now()
);
create index sign_in_failures_last on sign_in_failures (last_at);
grant select, insert, update, delete on sign_in_failures to rushwork_app;
