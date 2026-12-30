-- What the person who runs the server chose for one project. An empty column uses the value of the server,
-- which can change, so only the server knows it.
create table project_limits (
    project_id uuid primary key references projects on delete cascade,
    websites integer check (websites > 0),
    keys integer check (keys > 0),
    bytes bigint check (bytes > 0),
    per_minute integer check (per_minute > 0),
    jobs integer check (jobs > 0)
);

-- How often websites asked, one row for each day. No address and no key.
create table project_usage (
    project_id uuid not null references projects on delete cascade,
    day date not null,
    requests bigint not null default 0 check (requests >= 0),
    busiest_minute integer not null default 0 check (busiest_minute >= 0),
    primary key (project_id, day)
);

do $$
declare
    name text;
begin
    foreach name in array array['project_limits', 'project_usage'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
    end loop;
end $$;
grant select, insert on project_limits to rushwork_app;
grant update (websites, keys, bytes, per_minute, jobs) on project_limits to rushwork_app;
grant select, insert, delete on project_usage to rushwork_app;
grant update (requests, busiest_minute) on project_usage to rushwork_app;
create policy delivery on project_limits for select to rushwork_delivery using (project_id = (select current_project()));
grant select (project_id, per_minute) on project_limits to rushwork_delivery;

-- Storage counts the smaller copies of pictures too.
alter table media add column copy_bytes bigint not null default 0 check (copy_bytes >= 0);
grant update (copy_bytes) on media to rushwork_app;
-- Nobody noted the size of the copies that exist, so this is an estimate from their pixels.
-- The owner of the tables sees no row under FORCE, so it is lifted for this line, inside one transaction that locks the table.
alter table media no force row level security;
update media set copy_bytes = (select ceil(sum(bytes * (size::numeric / width) ^ 2)) from unnest(sizes) size)
where cardinality(sizes) > 0 and width > 0;
alter table media force row level security;

-- Which project the work is for. PostgreSQL reads it from the payload, so no caller can forget it.
-- Empty for the emails of accounts, and once the job is done.
update outbox_jobs set payload = payload || jsonb_build_object('project', split_part(payload -> 'files' ->> 0, '/', 1))
where kind = 'erase_files' and done_at is null and failed_at is null;
alter table outbox_jobs add column project_id uuid generated always as ((payload ->> 'project')::uuid) stored;
-- The next job of the next project, without reading everything that waits.
drop index outbox_jobs_waiting;
create index outbox_jobs_waiting on outbox_jobs (lane, coalesce(project_id, '00000000-0000-0000-0000-000000000000'), run_at, id)
where done_at is null and failed_at is null;
create index outbox_jobs_running on outbox_jobs (project_id) where leased_until is not null;

-- Row security shows the limits of one project at a time. The worker chooses between all of them,
-- so this opens a project for one number only, and closes it again.
create function jobs_allowed(project uuid) returns integer language plpgsql as $$
declare
    before text := coalesce(current_setting('rushwork.project', true), '');
    found integer;
begin
    perform set_config('rushwork.project', project::text, true);
    select l.jobs into found from project_limits l where l.project_id = project;
    perform set_config('rushwork.project', before, true);
    return found;
end $$;

-- The same for the days that nobody looks at any more.
create function forget_old_usage() returns void language plpgsql as $$
declare
    before text := coalesce(current_setting('rushwork.project', true), '');
    project uuid;
begin
    for project in select id from projects loop
        perform set_config('rushwork.project', project::text, true);
        delete from project_usage u where u.project_id = project and u.day <= (now() at time zone 'utc')::date - 30;
    end loop;
    perform set_config('rushwork.project', before, true);
end $$;
