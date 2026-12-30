-- Shown to the people in the project, never to visitors. The delivery role gets no right to it.
alter table projects add column description text not null default '' check (char_length(description) <= 160);
grant update (description) on projects to rushwork_app;

-- One value for each group of settings. The server knows the shape of each. Never a secret.
create table project_settings (
    project_id uuid not null references projects on delete cascade,
    section text not null check (section in ('website', 'content')),
    value jsonb not null check (jsonb_typeof(value) = 'object'),
    changed_at timestamptz not null default now(),
    changed_by uuid,
    primary key (project_id, section)
);
alter table project_settings enable row level security;
alter table project_settings force row level security;
create policy in_project on project_settings to rushwork_app
    using (project_id = (select current_project())) with check (project_id = (select current_project()));
grant select, insert, delete on project_settings to rushwork_app;
grant update (value, changed_at, changed_by) on project_settings to rushwork_app;
-- Websites read their own defaults and nothing else.
create policy delivery on project_settings for select to rushwork_delivery
    using (project_id = (select current_project()) and section = 'website');
grant select (project_id, section, value) on project_settings to rushwork_delivery;

-- The day somebody last opened the project. A day and no time, because colleagues can see it.
alter table project_members add column seen_on date;
grant update (seen_on) on project_members to rushwork_app;

-- What the list of projects shows of each one. Row security shows one project at a time, so this opens it and closes it again.
-- The permissions are those of the given role. The server uses them to decide who may see the website.
drop function members_in(uuid);
create function project_facts(project uuid, role uuid, out members bigint, out website text, out environment text, out words text[])
language plpgsql as $$
declare
    before text := coalesce(current_setting('rushwork.project', true), '');
begin
    perform set_config('rushwork.project', project::text, true);
    select count(*) into members from project_members m where m.project_id = project;
    select array_agg(p.permission) into words from role_permissions p where p.project_id = project and p.role_id = role;
    -- The first one that was added to production, and a proven one before one that waits.
    select w.host into website
    from websites w join environments e on e.project_id = w.project_id and e.id = w.environment_id
    where w.project_id = project
    order by e.kind = 'production' desc, w.state = 'verified' desc, w.created_at, w.id limit 1;
    -- The highest one that a key can read.
    select e.kind into environment from environments e
    where e.project_id = project and e.archived_at is null
      and (e.kind = 'development' or exists (select 1 from api_keys k
                                             where k.project_id = e.project_id and k.environment_id = e.id
                                               and k.revoked_at is null and (k.ends_at is null or k.ends_at > now())))
    order by array_position(array['production', 'staging', 'development'], e.kind) limit 1;
    perform set_config('rushwork.project', before, true);
end $$;
