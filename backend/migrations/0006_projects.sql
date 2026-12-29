-- Two locks on every project row: the query names the project, and PostgreSQL checks it again.
-- Not set, or empty: null, and null matches no row.
create function current_project() returns uuid language sql stable as $$
    select nullif(current_setting('rushwork.project', true), '')::uuid
$$;
-- Only for finding one's own memberships before a project is known.
create function current_person() returns uuid language sql stable as $$
    select nullif(current_setting('rushwork.person', true), '')::uuid
$$;

-- No row security here, because lists and the worker cross projects. Reading it needs a membership in the query.
create table projects (
    id uuid primary key,
    slug text not null unique check (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and char_length(slug) <= 60),
    name text not null check (char_length(name) between 1 and 80),
    created_at timestamptz not null default now(),
    -- Suspended counts more than archived. When it ends, the project is what it was before.
    archived_at timestamptz,
    archived_by uuid,
    suspended_at timestamptz,
    deleted_at timestamptz,
    deleted_by uuid,
    erase_at timestamptz,
    check ((archived_at is null) = (archived_by is null)),
    check ((deleted_at is null) = (deleted_by is null) and (deleted_at is null) = (erase_at is null))
);
create index projects_name on projects (name, id);
grant select, insert, delete on projects to rushwork_app;
grant update (name, archived_at, archived_by, suspended_at, deleted_at, deleted_by, erase_at) on projects to rushwork_app;
grant select (id, name, archived_at, suspended_at, deleted_at) on projects to rushwork_delivery;

create table roles (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    name text not null check (char_length(name) between 1 and 40),
    description text not null default '' check (char_length(description) <= 160),
    -- Holds every permission, also those that later versions add. Its rows in role_permissions stay empty.
    owner boolean not null default false,
    created_at timestamptz not null default now(),
    primary key (project_id, id)
);
create unique index roles_one_owner_role on roles (project_id) where owner;
create unique index roles_name on roles (project_id, lower(name));

create table role_permissions (
    project_id uuid not null,
    role_id uuid not null,
    permission text not null check (permission ~ '^[a-z_]+(\.[a-z_]+)+$'),
    primary key (project_id, role_id, permission),
    foreign key (project_id, role_id) references roles (project_id, id) on delete cascade
);

create table project_members (
    project_id uuid not null references projects on delete cascade,
    user_id uuid not null references users on delete cascade,
    role_id uuid not null,
    joined_at timestamptz not null default now(),
    primary key (project_id, user_id),
    foreign key (project_id, role_id) references roles (project_id, id)
);
create index project_members_user on project_members (user_id);
create index project_members_role on project_members (project_id, role_id);

create table invitations (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    email text not null check (char_length(email) <= 254),
    email_normalized text not null check (email_normalized = lower(email_normalized)),
    role_id uuid not null,
    invited_by uuid not null references users on delete cascade,
    -- Empty until the worker sends the link.
    token_hash bytea unique check (octet_length(token_hash) = 32),
    created_at timestamptz not null default now(),
    expires_at timestamptz not null default now() + interval '7 days',
    primary key (project_id, id),
    unique (project_id, email_normalized),
    foreign key (project_id, role_id) references roles (project_id, id) on delete cascade
);
create index invitations_role on invitations (project_id, role_id);
create index invitations_sender on invitations (invited_by);

create table environments (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    kind text not null check (kind in ('production', 'development', 'staging')),
    archived_at timestamptz check (kind = 'staging' or archived_at is null),
    primary key (project_id, id),
    unique (project_id, kind)
);

create table websites (
    project_id uuid not null,
    id uuid not null,
    environment_id uuid not null,
    -- One form only: lower case, and xn-- for other alphabets.
    host text not null check (host = lower(host) and char_length(host) <= 253),
    -- Public in DNS, so it is no secret. A new claim always gets a new one.
    proof text not null,
    state text not null default 'waiting' check (state in ('waiting', 'taken', 'verified', 'ended')),
    created_at timestamptz not null default now(),
    wait_ends_at timestamptz not null default now() + interval '7 days',
    verified_at timestamptz,
    checked_at timestamptz,
    missing_since timestamptz,
    ended_at timestamptz,
    -- What was found instead of the record: 'nothing', 'other', 'no_answer' or 'disagree'.
    found text check (found in ('nothing', 'other', 'no_answer', 'disagree')),
    answers boolean,
    answer_checked_at timestamptz,
    primary key (project_id, id),
    unique (project_id, host),
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade
);
-- Only a proven name counts as taken, so typing it first blocks nobody.
create unique index websites_verified on websites (host) where state = 'verified';
create index websites_environment on websites (project_id, environment_id);

create table api_keys (
    project_id uuid not null,
    id uuid not null,
    environment_id uuid not null,
    name text not null check (char_length(name) between 1 and 80),
    kind text not null check (kind in ('secret', 'public')),
    -- 8 characters to find the row, shown in lists.
    finder text not null unique check (char_length(finder) = 8),
    key_hash bytea not null check (octet_length(key_hash) = 32),
    drafts boolean not null default false check (kind = 'secret' or not drafts),
    created_by uuid,
    created_at timestamptz not null default now(),
    last_used_at timestamptz,
    ends_at timestamptz,
    revoked_at timestamptz,
    replaces uuid,
    primary key (project_id, id),
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade
);
create index api_keys_environment on api_keys (project_id, environment_id);

-- FORCE counts for the owner of the tables too. Permissive policies only: if one is lost, access closes.
do $$
declare
    name text;
begin
    foreach name in array array['roles', 'role_permissions', 'project_members', 'invitations', 'environments', 'websites', 'api_keys'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert, delete on %I to rushwork_app', name);
    end loop;
end $$;

-- project_id is missing from every list, so a row can never move to another project.
grant update (name, description) on roles to rushwork_app;
grant update (role_id) on project_members to rushwork_app;
grant update (token_hash, expires_at) on invitations to rushwork_app;
grant update (archived_at) on environments to rushwork_app;
grant update (proof, state, wait_ends_at, verified_at, checked_at, missing_since, ended_at, found, answers, answer_checked_at) on websites to rushwork_app;
grant update (last_used_at, ends_at, revoked_at) on api_keys to rushwork_app;

-- The three questions that come before the project is known. For reading only.
create policy own_membership on project_members for select to rushwork_app
    using (user_id = (select current_person()));
create policy by_token on invitations for select to rushwork_app
    using (token_hash = (select decode(nullif(current_setting('rushwork.invitation', true), ''), 'hex')));
create policy by_finder on api_keys for select to rushwork_delivery
    using (finder = (select nullif(current_setting('rushwork.finder', true), '')));

-- Delivery finds the key, and reads the environment and the proven websites of its project.
grant select (project_id, id, environment_id, name, kind, finder, key_hash, drafts, last_used_at, ends_at, revoked_at) on api_keys to rushwork_delivery;
grant update (last_used_at) on api_keys to rushwork_delivery;
grant select on environments to rushwork_delivery;
grant select (project_id, id, environment_id, host, state) on websites to rushwork_delivery;
create policy delivery on api_keys to rushwork_delivery
    using (project_id = (select current_project())) with check (project_id = (select current_project()));
create policy delivery on environments for select to rushwork_delivery using (project_id = (select current_project()));
create policy delivery on websites for select to rushwork_delivery using (project_id = (select current_project()));

-- The log keeps the ID of an erased project, so there is no foreign key.
alter table audit_events add column project_id uuid;
create index audit_events_project on audit_events (project_id, at desc) where project_id is not null;

-- Jobs that are no emails do not make the mail look slow.
alter table outbox_jobs add column mail boolean not null default true;
