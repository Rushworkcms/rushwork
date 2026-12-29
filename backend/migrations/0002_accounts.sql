-- Rights are given table by table to rushwork_app only. rushwork_delivery gets none here, and never will.

create table installation (
    id boolean primary key default true check (id),
    public_name text not null default 'Rushwork' check (char_length(public_name) between 1 and 60),
    sentence text not null default 'Structured content for your websites and apps.' check (char_length(sentence) <= 160),
    sign_in_layout text not null default 'split' check (sign_in_layout in ('split', 'centered')),
    setup_code_hash bytea check (octet_length(setup_code_hash) = 32),
    setup_code_ends_at timestamptz,
    setup_done_at timestamptz
);
insert into installation default values;
grant select, update on installation to rushwork_app;

create table users (
    id uuid primary key,
    email text not null check (char_length(email) <= 254),
    email_normalized text not null unique check (email_normalized = lower(email_normalized)),
    name text not null check (char_length(name) between 1 and 80),
    status text not null default 'active' check (status in ('active', 'suspended')),
    installation_owner boolean not null default false,
    email_confirmed_at timestamptz,
    -- Goes up when a password or email changes. A session with an older number is dead.
    security_version integer not null default 1,
    created_at timestamptz not null default now()
);
-- The database itself refuses a second installation owner.
create unique index users_one_installation_owner on users (installation_owner) where installation_owner;
grant select, insert, update on users to rushwork_app;

create table password_credentials (
    user_id uuid primary key references users on delete cascade,
    -- An Argon2id hash, then encrypted for this one user ID. Copied to another row it does not open.
    encrypted_hash bytea not null,
    key_id text not null,
    changed_at timestamptz not null default now()
);
grant select, insert, update on password_credentials to rushwork_app;

-- Accounts whose address is not proven yet. The ID becomes the user ID.
create table registrations (
    id uuid primary key,
    email text not null check (char_length(email) <= 254),
    email_normalized text not null,
    name text not null check (char_length(name) between 1 and 80),
    encrypted_hash bytea not null,
    key_id text not null,
    -- Empty until the worker sends the link.
    token_hash bytea unique check (octet_length(token_hash) = 32),
    created_at timestamptz not null default now(),
    expires_at timestamptz not null default now() + interval '24 hours'
);
create index registrations_email on registrations (email_normalized, created_at desc);
create index registrations_expiry on registrations (expires_at);
grant select, insert, update, delete on registrations to rushwork_app;

create table email_action_tokens (
    id uuid primary key,
    user_id uuid not null references users on delete cascade,
    purpose text not null check (purpose in ('confirm_email', 'reset', 'change_email', 'stop_change')),
    token_hash bytea unique check (octet_length(token_hash) = 32),
    new_email text check (char_length(new_email) <= 254),
    new_email_normalized text,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null default now() + interval '24 hours',
    used_at timestamptz,
    check ((purpose = 'change_email') = (new_email is not null and new_email_normalized is not null))
);
create index email_action_tokens_open on email_action_tokens (user_id, purpose) where used_at is null;
create index email_action_tokens_expiry on email_action_tokens (expires_at);
grant select, insert, update, delete on email_action_tokens to rushwork_app;
