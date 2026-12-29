-- A passkey proves the device and its owner at once, so it opens an account without the password and the code.
create table passkeys (
    id uuid primary key,
    user_id uuid not null references users on delete cascade,
    -- Chosen by the device. The same one can never open two accounts.
    credential_id bytea not null unique check (octet_length(credential_id) between 1 and 1023),
    name text not null check (char_length(name) between 1 and 80),
    -- The public key and its counter. Nothing in it is secret.
    passkey jsonb not null,
    created_at timestamptz not null default now(),
    last_used_at timestamptz
);
create index passkeys_user on passkeys (user_id);
grant select, insert, update (passkey, last_used_at), delete on passkeys to rushwork_app;

-- One question to a device. Its row is deleted by the answer, right or wrong, so no answer counts twice.
create table passkey_tries (
    token_hash bytea primary key check (octet_length(token_hash) = 32),
    purpose text not null check (purpose in ('sign_in', 'check', 'add')),
    session_id uuid references sessions on delete cascade,
    state jsonb not null,
    ends_at timestamptz not null default now() + interval '5 minutes',
    check ((purpose = 'sign_in') = (session_id is null))
);
create index passkey_tries_session on passkey_tries (session_id);
create index passkey_tries_expiry on passkey_tries (ends_at);
grant select, insert, delete on passkey_tries to rushwork_app;

-- Accounts at Google, Microsoft or GitHub that may open an account here. Never found by email address:
-- only somebody who is signed in here can add one.
create table connected_accounts (
    id uuid primary key,
    user_id uuid not null references users on delete cascade,
    provider text not null check (provider in ('google', 'microsoft', 'github')),
    -- Who says so, and the ID there that never changes.
    issuer text not null,
    subject text not null check (char_length(subject) between 1 and 255),
    -- Only for the list on the security page.
    label text not null check (char_length(label) <= 320),
    created_at timestamptz not null default now(),
    last_used_at timestamptz,
    unique (issuer, subject),
    unique (user_id, provider)
);
grant select, insert, update (label, last_used_at), delete on connected_accounts to rushwork_app;

-- A browser that is on its way to a provider and back. The state, the nonce and the PKCE verifier are made from
-- the token in its cookie, so none of them is stored here.
create table provider_tries (
    token_hash bytea primary key check (octet_length(token_hash) = 32),
    provider text not null,
    -- Set when somebody signed in connects an account. Empty for a sign-in.
    session_id uuid references sessions on delete cascade,
    next text not null check (char_length(next) <= 300),
    ends_at timestamptz not null default now() + interval '10 minutes'
);
create index provider_tries_session on provider_tries (session_id);
create index provider_tries_expiry on provider_tries (ends_at);
grant select, insert, delete on provider_tries to rushwork_app;
