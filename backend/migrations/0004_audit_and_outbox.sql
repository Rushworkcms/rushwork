-- No free text: every value is an ID, a fixed word or an address, so no secret can slip in.
create table audit_events (
    id uuid primary key,
    at timestamptz not null default now(),
    actor_id uuid,
    action text not null check (action ~ '^[a-z_]+(\.[a-z_]+)+$'),
    target_type text check (target_type ~ '^[a-z_]+$'),
    target_id uuid,
    device_label text not null check (char_length(device_label) <= 60),
    address inet not null,
    request_id uuid not null,
    check ((target_type is null) = (target_id is null))
);
create index audit_events_target on audit_events (target_id, at desc);
create index audit_events_actor on audit_events (actor_id, at desc);
-- Add and read. Never change, never delete.
grant select, insert on audit_events to rushwork_app;

-- Written in the same transaction as the change it belongs to. Holds IDs only, never a link, a token or an address.
create table outbox_jobs (
    id uuid primary key,
    kind text not null,
    payload jsonb not null,
    created_at timestamptz not null default now(),
    run_at timestamptz not null default now(),
    tries integer not null default 0,
    leased_until timestamptz,
    done_at timestamptz,
    failed_at timestamptz
);
create index outbox_jobs_waiting on outbox_jobs (run_at) where done_at is null and failed_at is null;
create index outbox_jobs_created on outbox_jobs (created_at);
grant select, insert, update, delete on outbox_jobs to rushwork_app;
