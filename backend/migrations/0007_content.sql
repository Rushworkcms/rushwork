-- The shape of content, and the content itself. Documents are JSON, checked by the server against the shape.
create table languages (
    project_id uuid not null references projects on delete cascade,
    code text not null check (code ~ '^[a-z]{2,3}(-[A-Z][a-z]{3})?(-([A-Z]{2}|[0-9]{3}))?$'),
    -- Holds the values that are the same in every language.
    main boolean not null default false,
    added_at timestamptz not null default now(),
    primary key (project_id, code)
);
create unique index languages_one_main on languages (project_id) where main;
insert into languages (project_id, code, main) select id, 'en', true from projects;

-- `key` is what websites use. It never changes. `name` is for people and can change at any time.
create table content_types (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    kind text not null check (kind in ('collection', 'single', 'component')),
    key text not null check (key ~ '^[a-z][a-z0-9_]{0,39}$'),
    name text not null check (char_length(name) between 1 and 80),
    description text not null default '' check (char_length(description) <= 160),
    created_at timestamptz not null default now(),
    primary key (project_id, id),
    unique (project_id, key)
);

create table content_fields (
    project_id uuid not null,
    id uuid not null,
    type_id uuid not null,
    key text not null check (key ~ '^[a-z][a-z0-9_]{0,39}$'),
    name text not null check (char_length(name) between 1 and 80),
    help text not null default '' check (char_length(help) <= 160),
    shape jsonb not null check (shape ? 'kind'),
    required boolean not null default false,
    localized boolean not null default false,
    position integer not null,
    -- A retired field is hidden from editors and websites. Its values stay in every document.
    retired_at timestamptz,
    primary key (project_id, id),
    unique (project_id, type_id, key),
    foreign key (project_id, type_id) references content_types (project_id, id) on delete cascade
);

create table entries (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    type_id uuid not null,
    single boolean not null default false,
    created_at timestamptz not null default now(),
    created_by uuid,
    changed_at timestamptz not null default now(),
    changed_by uuid,
    deleted_at timestamptz,
    deleted_by uuid,
    erase_at timestamptz,
    primary key (project_id, id),
    foreign key (project_id, type_id) references content_types (project_id, id),
    check ((deleted_at is null) = (erase_at is null))
);
create unique index entries_single on entries (project_id, type_id) where single;
create index entries_changed on entries (project_id, type_id, changed_at desc, id desc);

-- One row for each language an entry is written in, with what lists need from its newest version.
create table entry_languages (
    project_id uuid not null,
    entry_id uuid not null,
    language text not null,
    type_id uuid not null,
    number integer not null check (number > 0),
    title text check (char_length(title) <= 200),
    -- Empty for a deleted entry, so its address is free for another one.
    slug text,
    changed_at timestamptz not null default now(),
    changed_by uuid,
    primary key (project_id, entry_id, language),
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade,
    foreign key (project_id, language) references languages (project_id, code)
);
create unique index entry_languages_slug on entry_languages (project_id, type_id, language, slug) where slug is not null;
create index entry_languages_language on entry_languages (project_id, language);

-- Every save adds a version. No role may change one.
create table entry_versions (
    project_id uuid not null,
    entry_id uuid not null,
    language text not null,
    number integer not null check (number > 0),
    document jsonb not null check (jsonb_typeof(document) = 'object'),
    saved_at timestamptz not null default now(),
    saved_by uuid,
    primary key (project_id, entry_id, language, number),
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade
);

-- What the newest version of an entry points to, so that nothing in use is deleted by accident.
create table entry_references (
    project_id uuid not null,
    entry_id uuid not null,
    language text not null,
    target_id uuid not null,
    primary key (project_id, entry_id, language, target_id),
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade,
    foreign key (project_id, target_id) references entries (project_id, id) on delete cascade
);
create index entry_references_target on entry_references (project_id, target_id);

do $$
declare
    name text;
begin
    foreach name in array array['languages', 'content_types', 'content_fields', 'entries', 'entry_languages', 'entry_versions', 'entry_references'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert, delete on %I to rushwork_app', name);
    end loop;
end $$;
revoke delete on entry_versions from rushwork_app;
grant update (name, description) on content_types to rushwork_app;
grant update (name, help, shape, required, localized, position, retired_at) on content_fields to rushwork_app;
grant update (changed_at, changed_by, deleted_at, deleted_by, erase_at) on entries to rushwork_app;
grant update (number, title, slug, changed_at, changed_by) on entry_languages to rushwork_app;
