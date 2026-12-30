-- A name is for the people in the project. One website can be the main one: the list of projects shows it.
alter table websites
    add column name text not null default '' check (char_length(name) <= 80),
    add column main boolean not null default false;
create unique index websites_main on websites (project_id) where main;
-- Moving a website to another environment. The combined foreign key keeps it in its project.
grant update (name, main, environment_id) on websites to rushwork_app;

-- Where an app may publish. An app without a row here publishes nowhere.
create table app_environments (
    project_id uuid not null,
    app_id uuid not null,
    environment_id uuid not null,
    primary key (project_id, app_id, environment_id),
    foreign key (project_id, app_id) references apps (project_id, id) on delete cascade,
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade
);
create index app_environments_environment on app_environments (project_id, environment_id);
alter table app_environments enable row level security;
alter table app_environments force row level security;
create policy in_project on app_environments to rushwork_app
    using (project_id = (select current_project())) with check (project_id = (select current_project()));
grant select, insert, delete on app_environments to rushwork_app;

-- Production gets rights of its own. Whoever could do it until now still can.
-- The owner of the tables sees no row under FORCE, so it is lifted for these lines. Nobody else can look in between,
-- because all of this is one transaction that locks the tables.
alter table role_permissions no force row level security;
alter table apps no force row level security;
alter table environments no force row level security;
alter table app_environments no force row level security;

insert into role_permissions (project_id, role_id, permission)
select project_id, role_id, permission || '_production'
from role_permissions where permission in ('content.publish', 'keys.manage');

insert into app_environments (project_id, app_id, environment_id)
select a.project_id, a.id, e.id
from apps a join environments e on e.project_id = a.project_id
where a.removed_at is null and 'content.publish' = any (a.permissions);

alter table role_permissions force row level security;
alter table apps force row level security;
alter table environments force row level security;
alter table app_environments force row level security;

-- As before, and the main website comes first.
create or replace function project_facts(project uuid, role uuid, out members bigint, out website text, out environment text, out words text[])
language plpgsql as $$
declare
    before text := coalesce(current_setting('rushwork.project', true), '');
begin
    perform set_config('rushwork.project', project::text, true);
    select count(*) into members from project_members m where m.project_id = project;
    select array_agg(p.permission) into words from role_permissions p where p.project_id = project and p.role_id = role;
    -- Without a main one, the first that was added to production, and a proven one before one that waits.
    select w.host into website
    from websites w join environments e on e.project_id = w.project_id and e.id = w.environment_id
    where w.project_id = project
    order by w.main desc, e.kind = 'production' desc, w.state = 'verified' desc, w.created_at, w.id limit 1;
    -- The highest one that a key can read.
    select e.kind into environment from environments e
    where e.project_id = project and e.archived_at is null
      and (e.kind = 'development' or exists (select 1 from api_keys k
                                             where k.project_id = e.project_id and k.environment_id = e.id
                                               and k.revoked_at is null and (k.ends_at is null or k.ends_at > now())))
    order by array_position(array['production', 'staging', 'development'], e.kind) limit 1;
    perform set_config('rushwork.project', before, true);
end $$;
