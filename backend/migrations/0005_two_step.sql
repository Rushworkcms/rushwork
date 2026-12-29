-- When this session last proved the password, and the code where there is one.
alter table sessions add column checked_at timestamptz not null default now();
update sessions set checked_at = created_at;

create table mfa_authenticators (
    id uuid primary key,
    user_id uuid not null references users on delete cascade,
    -- Encrypted for this one user ID with its own key. Copied to another row it does not open.
    encrypted_secret bytea not null,
    key_id text not null,
    state text not null default 'waiting' check (state in ('waiting', 'active')),
    -- The 30-second step of the newest accepted code. That code, and every older one, is used up.
    last_step bigint not null default 0,
    -- Wrong codes while it is being added.
    failures integer not null default 0,
    created_at timestamptz not null default now(),
    confirmed_at timestamptz,
    check ((state = 'active') = (confirmed_at is not null))
);
-- The database itself refuses a second active app, and a second one that is being added.
create unique index mfa_authenticators_one_per_state on mfa_authenticators (user_id, state);
grant select, insert, update, delete on mfa_authenticators to rushwork_app;

create table mfa_recovery_codes (
    -- 120 random bits, so a fast hash is enough.
    code_hash bytea primary key check (octet_length(code_hash) = 32),
    user_id uuid not null references users on delete cascade,
    created_at timestamptz not null default now(),
    used_at timestamptz
);
create index mfa_recovery_codes_user on mfa_recovery_codes (user_id);
grant select, insert, update, delete on mfa_recovery_codes to rushwork_app;

-- The password was right and the code is missing. This is not a session, and no session is made from it without a code.
create table sign_in_challenges (
    id uuid primary key,
    user_id uuid not null references users on delete cascade,
    token_hash bytea not null unique check (octet_length(token_hash) = 32),
    security_version integer not null,
    device_id uuid references known_devices on delete set null,
    failures integer not null default 0,
    ends_at timestamptz not null default now() + interval '5 minutes'
);
create index sign_in_challenges_user on sign_in_challenges (user_id);
create index sign_in_challenges_device on sign_in_challenges (device_id);
create index sign_in_challenges_expiry on sign_in_challenges (ends_at);
grant select, insert, update, delete on sign_in_challenges to rushwork_app;

-- The one place that says who must use two-step codes. Asked on every request, so a new duty counts at once.
create function two_step_required(person uuid) returns boolean language sql stable as $$
    select installation_owner from users where id = person
$$;
create function two_step_on(person uuid) returns boolean language sql stable as $$
    select exists (select 1 from mfa_authenticators where user_id = person and state = 'active')
$$;
