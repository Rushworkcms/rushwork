-- Values that can be found. Under row security PostgreSQL uses an index only for comparisons that are marked leakproof.
-- Those of uuid, text, float8, int8 and timestamptz are, and those of jsonb are not. So chosen fields have their
-- values in rows of their own, below indexes that are the same for every project.

-- What the fields of one environment are found by, and whether that is ready.
create table field_indexes (
    project_id uuid not null,
    environment_id uuid not null,
    field_id uuid not null,
    -- `filter` is for websites. `unique` lets no two entries have the same value.
    rule text not null check (rule in ('filter', 'unique')),
    state text not null default 'pending' check (state in ('pending', 'ready', 'failed')),
    changed_at timestamptz not null default now(),
    primary key (project_id, environment_id, field_id, rule),
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade,
    foreign key (project_id, field_id) references content_fields (project_id, id) on delete cascade
);
create index field_indexes_field on field_indexes (project_id, field_id);

-- The newest saved values. Their fields are those of development.
create table entry_values (
    project_id uuid not null,
    field_id uuid not null,
    entry_id uuid not null,
    language text not null,
    -- A field with several values has a row for each.
    position integer not null check (position > 0),
    -- The first 16 bytes of the SHA-256 of the whole value, because a long text does not fit into an index.
    exact uuid not null,
    -- For order and ranges. A text has its first 200 characters here.
    words text check (char_length(words) <= 200),
    number double precision,
    whole bigint,
    moment timestamptz,
    -- Nobody else may have this value.
    taken boolean not null default false,
    primary key (project_id, field_id, entry_id, language, position),
    foreign key (project_id, field_id) references content_fields (project_id, id) on delete cascade,
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade
);
create index entry_values_entry on entry_values (project_id, entry_id, language);
create index entry_values_exact on entry_values (project_id, field_id, language, exact, entry_id);
-- The rule itself. A question before saving could not see somebody who saves at the same moment.
create unique index entry_values_taken on entry_values (project_id, field_id, language, exact) where taken;

-- The same for published copies. `environment_id` says whose types the values were read with, and `source_id` where the
-- copy is: websites of staging and development also get what is only in production. Never a private field.
create table published_values (
    project_id uuid not null,
    environment_id uuid not null,
    field_id uuid not null,
    source_id uuid not null,
    entry_id uuid not null,
    language text not null,
    position integer not null check (position > 0),
    exact uuid not null,
    words text check (char_length(words) <= 200),
    number double precision,
    whole bigint,
    moment timestamptz,
    taken boolean not null default false check (not taken or source_id = environment_id),
    primary key (project_id, environment_id, field_id, entry_id, language, source_id, position),
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade,
    foreign key (project_id, field_id) references content_fields (project_id, id) on delete cascade,
    foreign key (project_id, source_id, entry_id, language)
        references published_documents (project_id, environment_id, entry_id, language) on delete cascade
);
create index published_values_copy on published_values (project_id, source_id, entry_id, language);
create index published_values_field on published_values (project_id, field_id);
create index published_values_exact on published_values (project_id, environment_id, field_id, language, exact, entry_id);
create index published_values_words on published_values (project_id, environment_id, field_id, language, words, entry_id) where words is not null;
create index published_values_number on published_values (project_id, environment_id, field_id, language, number, entry_id) where number is not null;
create index published_values_whole on published_values (project_id, environment_id, field_id, language, whole, entry_id) where whole is not null;
create index published_values_moment on published_values (project_id, environment_id, field_id, language, moment, entry_id) where moment is not null;
create unique index published_values_taken on published_values (project_id, environment_id, field_id, language, exact) where taken;

do $$
declare
    name text;
begin
    foreach name in array array['field_indexes', 'entry_values', 'published_values'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
    end loop;
end $$;
grant select, insert, delete on field_indexes, entry_values, published_values to rushwork_app;
grant update (state, changed_at) on field_indexes to rushwork_app;
grant update (taken) on entry_values, published_values to rushwork_app;

create policy delivery on field_indexes for select to rushwork_delivery using (project_id = (select current_project()));
create policy delivery on published_values for select to rushwork_delivery using (project_id = (select current_project()));
grant select (project_id, environment_id, field_id, rule, state) on field_indexes to rushwork_delivery;
grant select (project_id, environment_id, field_id, source_id, entry_id, language, position, exact, words, number, whole, moment)
    on published_values to rushwork_delivery;

-- Preparing a filter, and starting a rule. Both read every entry of the type.
alter table type_jobs
    drop constraint type_jobs_kind_check,
    drop constraint type_jobs_check,
    drop constraint type_jobs_check1,
    add constraint type_jobs_kind_check check (kind in ('fill', 'clean', 'filter', 'unique')),
    add constraint type_jobs_field_check check ((kind = 'clean') = (field_id is null)),
    add constraint type_jobs_environment_check check ((kind = 'fill') = (environment_id is null)),
    -- Every entry is read. What is left is to turn the rule on, while nobody saves.
    add column read_all boolean not null default false,
    -- Entries with the same value, where the rule could not start.
    add column found uuid[] not null default '{}' check (cardinality(found) <= 20);
grant update (read_all, found) on type_jobs to rushwork_app;
