-- The content types as they were at a release. The highest number counts.
-- Development has no rows here, because it always reads the newest.
create table environment_types (
    project_id uuid not null,
    environment_id uuid not null,
    number integer not null check (number > 0),
    types jsonb not null check (jsonb_typeof(types) = 'array'),
    released_at timestamptz not null default now(),
    released_by uuid,
    -- Empty for the copies that this migration makes.
    release_id uuid,
    primary key (project_id, environment_id, number),
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade
);

-- One move of types and entries from one environment to another. All of it, or nothing.
create table releases (
    project_id uuid not null references projects on delete cascade,
    -- Made by the browser, so sending it twice makes one release.
    id uuid not null,
    number integer not null check (number > 0),
    from_id uuid not null,
    to_id uuid not null,
    state text not null default 'waiting' check (state in ('waiting', 'running', 'finished', 'failed')),
    -- How much was chosen, and how many entries are checked so far.
    types integer not null check (types >= 0),
    entries integer not null check (entries between 0 and 1000),
    done integer not null default 0,
    -- Fixed words, IDs and keys of fields. Never a title or a value.
    problems jsonb not null default '[]' check (jsonb_typeof(problems) = 'array'),
    started_by uuid,
    started_at timestamptz not null default now(),
    finished_at timestamptz,
    primary key (project_id, id),
    unique (project_id, number),
    foreign key (project_id, from_id) references environments (project_id, id) on delete cascade,
    foreign key (project_id, to_id) references environments (project_id, id) on delete cascade,
    check (from_id <> to_id),
    check (types + entries > 0)
);
create index releases_to on releases (project_id, to_id, number desc);
create index releases_from on releases (project_id, from_id);
alter table environment_types add foreign key (project_id, release_id) references releases (project_id, id) on delete cascade;
create index environment_types_release on environment_types (project_id, release_id);

-- What moves, in exactly the version that the summary showed.
create table release_items (
    project_id uuid not null,
    release_id uuid not null,
    place integer not null,
    type_id uuid,
    -- The type as it was then. It can be deleted later, and the release still says what it did.
    definition jsonb check (jsonb_typeof(definition) = 'object'),
    entry_id uuid,
    language text,
    number integer check (number > 0),
    primary key (project_id, release_id, place),
    foreign key (project_id, release_id) references releases (project_id, id) on delete cascade,
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade,
    check ((type_id is not null and definition is not null and entry_id is null and language is null and number is null)
        or (type_id is null and definition is null and entry_id is not null and language is not null and number is not null))
);
create index release_items_entry on release_items (project_id, entry_id) where entry_id is not null;

do $$
declare
    name text;
begin
    foreach name in array array['environment_types', 'releases', 'release_items'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert on %I to rushwork_app', name);
    end loop;
end $$;
-- A copy that websites already use never changes, and neither does what somebody chose.
grant update (state, done, problems, finished_at) on releases to rushwork_app;
create policy delivery on environment_types for select to rushwork_delivery using (project_id = (select current_project()));
grant select (project_id, environment_id, number, types) on environment_types to rushwork_delivery;

-- A value whose field is not released there stays behind. The entry then counts as changed until it is released again.
alter table published_documents add column left_out boolean not null default false;
grant update (left_out) on published_documents to rushwork_app;

-- A thousand entries take longer than an email may wait.
alter table outbox_jobs drop constraint outbox_jobs_lane_check;
alter table outbox_jobs add constraint outbox_jobs_lane_check check (lane in ('main', 'webhooks', 'slow', 'releases'));

-- Every environment starts with the types of today, so no website changes on the day of the update.
-- The owner of the tables sees no row under FORCE, so it is lifted for these lines. Nobody else can look in between,
-- because all of this is one transaction that locks the tables.
alter table content_types no force row level security;
alter table content_fields no force row level security;
alter table environments no force row level security;
alter table environment_types no force row level security;

insert into environment_types (project_id, environment_id, number, types)
select e.project_id, e.id, 1, t.types
from environments e join (
    select t.project_id, jsonb_agg(jsonb_build_object(
        'id', t.id, 'kind', t.kind, 'key', t.key, 'name', t.name, 'description', t.description,
        'preview_path', t.preview_path, 'needs_review', t.needs_review,
        'fields', coalesce((
            select jsonb_agg(jsonb_build_object(
                'id', f.id, 'key', f.key, 'name', f.name, 'help', f.help, 'shape', f.shape,
                'required', f.required, 'localized', f.localized, 'retired_at', f.retired_at) order by f.position, f.id)
            from content_fields f where f.project_id = t.project_id and f.type_id = t.id), '[]')) order by t.key) as types
    from content_types t group by t.project_id
) t on t.project_id = e.project_id
where e.kind <> 'development';

alter table content_types force row level security;
alter table content_fields force row level security;
alter table environments force row level security;
alter table environment_types force row level security;
