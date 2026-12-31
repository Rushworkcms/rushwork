-- What a type looks like now stays in content_types and content_fields.
alter table content_types
    add column plural text check (char_length(plural) between 1 and 80),
    -- The newest one in type_versions. 0 before the first field.
    add column version integer not null default 0 check (version >= 0),
    -- The last version that changed the kind of a value. Older approvals no longer count.
    add column values_changed_in integer not null default 0 check (values_changed_in >= 0),
    add column changed_at timestamptz,
    add column changed_by uuid,
    add column archived_at timestamptz;

-- `slot` is the name of the value inside stored documents. `key` is only a label on top of it, so a field can get
-- another key and no document changes. `earlier` holds the slots and shapes from before a change of kind.
alter table content_fields
    add column slot text check (slot ~ '^[a-z][a-z0-9_]{0,59}$'),
    add column earlier jsonb not null default '[]'
        check (case when jsonb_typeof(earlier) = 'array' then jsonb_array_length(earlier) <= 5 else false end),
    add column settings jsonb not null default '{}' check (jsonb_typeof(settings) = 'object');

-- What people are working on. Nothing else reads it.
create table type_drafts (
    project_id uuid not null,
    type_id uuid not null,
    definition jsonb not null check (jsonb_typeof(definition) = 'object'),
    based_on integer not null check (based_on >= 0),
    revision integer not null default 1 check (revision > 0),
    changed_at timestamptz not null default now(),
    changed_by uuid,
    primary key (project_id, type_id),
    foreign key (project_id, type_id) references content_types (project_id, id) on delete cascade
);

-- The fields of a type after each change. No role may change one.
create table type_versions (
    project_id uuid not null,
    type_id uuid not null,
    number integer not null check (number > 0),
    definition jsonb not null check (jsonb_typeof(definition) = 'object'),
    hash bytea not null check (octet_length(hash) = 32),
    published_at timestamptz not null default now(),
    published_by uuid,
    primary key (project_id, type_id, number),
    foreign key (project_id, type_id) references content_types (project_id, id) on delete cascade
);

-- The owner of the tables sees no row under FORCE, so it is lifted for these lines. Nobody else can look in between,
-- because all of this is one transaction that locks the tables.
alter table content_types no force row level security;
alter table content_fields no force row level security;

update content_fields set slot = key;
update content_types set version = 1;
-- The same words as `keep_version` in the server.
insert into type_versions (project_id, type_id, number, definition, hash)
select n.project_id, n.id, 1, n.definition, sha256(convert_to(n.definition::text, 'UTF8'))
from (
    select t.project_id, t.id, jsonb_build_object('fields', coalesce(jsonb_agg(jsonb_build_object(
        'id', f.id, 'key', f.key, 'slot', f.slot, 'earlier', f.earlier, 'name', f.name, 'help', f.help, 'shape', f.shape,
        'settings', f.settings, 'required', f.required, 'localized', f.localized, 'retired_at', f.retired_at)
        order by f.position, f.id) filter (where f.id is not null), '[]')) as definition
    from content_types t left join content_fields f on f.project_id = t.project_id and f.type_id = t.id
    group by t.project_id, t.id
) n;

alter table content_types force row level security;
alter table content_fields force row level security;

alter table content_fields
    alter column slot set not null,
    add unique (project_id, type_id, slot),
    -- Checked at the end of a statement, so that two fields can swap their keys.
    drop constraint content_fields_project_id_type_id_key_key,
    add unique (project_id, type_id, key) deferrable initially immediate;

do $$
declare
    name text;
begin
    foreach name in array array['type_drafts', 'type_versions'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert, delete on %I to rushwork_app', name);
    end loop;
end $$;
-- The server cleans up behind the newest 200. Those it cannot delete.
create policy only_old on type_versions as restrictive for delete to rushwork_app
    using (number <= (select t.version - 200 from content_types t where t.project_id = type_versions.project_id and t.id = type_versions.type_id));

grant update (definition, based_on, revision, changed_at, changed_by) on type_drafts to rushwork_app;
grant update (plural, version, values_changed_in, changed_at, changed_by, archived_at) on content_types to rushwork_app;
grant update (key, slot, earlier, settings) on content_fields to rushwork_app;
