-- One look at one version. Older ones stay, because a planned change can still need them.
create table reviews (
    project_id uuid not null,
    entry_id uuid not null,
    language text not null,
    number integer not null check (number > 0),
    state text not null default 'asked' check (state in ('asked', 'approved', 'changes_wanted')),
    note text not null default '' check (char_length(note) <= 1000),
    asked_by uuid not null,
    asked_at timestamptz not null default now(),
    decided_by uuid,
    decided_at timestamptz,
    answer text not null default '' check (char_length(answer) <= 1000),
    primary key (project_id, entry_id, language, number),
    foreign key (project_id, entry_id, language, number)
        references entry_versions (project_id, entry_id, language, number) on delete cascade,
    check ((state = 'asked') = (decided_by is null) and (decided_by is null) = (decided_at is null))
);
create index reviews_waiting on reviews (project_id, entry_id) where state = 'asked';

alter table content_types add column needs_review boolean not null default false;
grant update (needs_review) on content_types to rushwork_app;

-- What the worker publishes or takes offline later. The version is fixed when somebody plans it.
create table planned_changes (
    project_id uuid not null,
    id uuid not null,
    entry_id uuid not null,
    language text not null,
    environment_id uuid not null,
    action text not null check (action in ('publish', 'unpublish')),
    number integer check (number > 0),
    run_at timestamptz not null,
    planned_by uuid not null,
    planned_at timestamptz not null default now(),
    -- A fixed word, when the time came and it could not be done.
    failed text check (failed ~ '^[a-z_]+$'),
    primary key (project_id, id),
    unique (project_id, entry_id, language, environment_id, action),
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade,
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade,
    foreign key (project_id, language) references languages (project_id, code),
    check ((action = 'publish') = (number is not null))
);
create index planned_changes_next on planned_changes (project_id, run_at);

create table webhooks (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    environment_id uuid not null,
    name text not null check (char_length(name) between 1 and 80),
    -- It can hold a secret of the other side, so it stands in no log.
    url text not null check (char_length(url) <= 2000),
    events text[] not null check (cardinality(events) between 1 and 20),
    -- The signing secret is made from this and a key outside the database, and is stored nowhere.
    salt bytea not null check (octet_length(salt) = 32),
    -- Signs too until then, so a new secret can be put in place without a gap.
    old_salt bytea check (octet_length(old_salt) = 32),
    old_ends_at timestamptz,
    -- Why it is off: 'person', 'gone' or 'failing'.
    off text check (off in ('person', 'gone', 'failing')),
    worked_at timestamptz,
    created_by uuid,
    created_at timestamptz not null default now(),
    primary key (project_id, id),
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade
);
create index webhooks_environment on webhooks (project_id, environment_id);

create table webhook_messages (
    project_id uuid not null,
    id uuid not null,
    webhook_id uuid not null,
    event text not null,
    -- Exactly what is signed and sent.
    body text not null,
    created_at timestamptz not null default now(),
    state text not null default 'waiting' check (state in ('waiting', 'delivered', 'failed')),
    tries integer not null default 0,
    tried_at timestamptz,
    status integer,
    problem text check (problem in ('no_address', 'forbidden', 'no_answer', 'refused')),
    primary key (project_id, id),
    foreign key (project_id, webhook_id) references webhooks (project_id, id) on delete cascade
);
create index webhook_messages_newest on webhook_messages (project_id, webhook_id, id desc);
create index webhook_messages_old on webhook_messages (project_id, created_at);

-- A program that works in one project with a token of its own. It is no account and signs in nowhere.
create table apps (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    name text not null check (char_length(name) between 1 and 80),
    description text not null default '' check (char_length(description) <= 160),
    permissions text[] not null,
    finder text not null unique check (char_length(finder) = 8),
    token_hash bytea not null check (octet_length(token_hash) = 32),
    -- Whoever made the token that works now. A version of this app counts as written by them.
    created_by uuid,
    created_at timestamptz not null default now(),
    last_used_at timestamptz,
    -- The row stays, because versions and events name it.
    removed_at timestamptz,
    primary key (project_id, id)
);

do $$
declare
    name text;
begin
    foreach name in array array['reviews', 'planned_changes', 'webhooks', 'webhook_messages', 'apps'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert, delete on %I to rushwork_app', name);
    end loop;
end $$;
grant update (state, note, asked_by, asked_at, decided_by, decided_at, answer) on reviews to rushwork_app;
grant update (failed) on planned_changes to rushwork_app;
grant update (environment_id, name, url, events, salt, old_salt, old_ends_at, off, worked_at) on webhooks to rushwork_app;
grant update (state, tries, tried_at, status, problem) on webhook_messages to rushwork_app;
grant update (name, description, permissions, finder, token_hash, created_by, last_used_at, removed_at) on apps to rushwork_app;

-- The question that comes before the project is known. For reading only.
create policy by_finder on apps for select to rushwork_app
    using (finder = (select nullif(current_setting('rushwork.finder', true), '')));

-- Whoever can write a version. With the rights of the one who asks, so row security counts here too.
create view actors with (security_invoker = true) as
    select id, name from users
    union all
    select id, name || ' (app)' from apps;
grant select on actors to rushwork_app;

-- Webhooks wait in a lane of their own, so a slow receiver holds up no email.
alter table outbox_jobs add column lane text not null default 'main' check (lane in ('main', 'webhooks'));
