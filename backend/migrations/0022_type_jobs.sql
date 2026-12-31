-- Work that follows the publishing of a type. The worker does it in small steps, and `after_*` says where it goes on.
create table type_jobs (
    project_id uuid not null,
    id uuid not null,
    type_id uuid not null,
    kind text not null check (kind in ('fill', 'clean')),
    -- The field that gets its start value.
    field_id uuid,
    -- The one whose published copies hold values that became private.
    environment_id uuid,
    -- What the type was when somebody asked for it.
    version integer not null check (version > 0),
    state text not null default 'waiting' check (state in ('waiting', 'running', 'finished', 'failed', 'stopped')),
    -- Counts of entries.
    total integer not null default 0 check (total >= 0),
    done integer not null default 0 check (done >= 0),
    skipped integer not null default 0 check (skipped >= 0),
    after_entry uuid,
    after_language text,
    -- A word for why it stopped or failed. Never a value.
    problem text check (char_length(problem) between 1 and 60),
    started_by uuid not null,
    stopped_by uuid,
    created_at timestamptz not null default now(),
    changed_at timestamptz not null default now(),
    ended_at timestamptz,
    primary key (project_id, id),
    foreign key (project_id, type_id) references content_types (project_id, id) on delete cascade,
    foreign key (project_id, field_id) references content_fields (project_id, id) on delete cascade,
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade,
    check ((kind = 'fill') = (field_id is not null)),
    check ((kind = 'clean') = (environment_id is not null))
);
create index type_jobs_of_type on type_jobs (project_id, type_id, id);
create index type_jobs_field on type_jobs (project_id, field_id) where field_id is not null;
create index type_jobs_environment on type_jobs (project_id, environment_id) where environment_id is not null;

alter table type_jobs enable row level security;
alter table type_jobs force row level security;
create policy in_project on type_jobs to rushwork_app
    using (project_id = (select current_project())) with check (project_id = (select current_project()));
grant select, insert, delete on type_jobs to rushwork_app;
grant update (version, state, total, done, skipped, after_entry, after_language, problem, started_by, stopped_by, changed_at, ended_at)
    on type_jobs to rushwork_app;

-- Which field points to the entry, where in the document that is, and whether nobody else may choose it.
alter table entry_references
    add column field_id uuid,
    add column position integer,
    add column once boolean not null default false,
    drop constraint entry_references_pkey;

-- The owner of the tables sees no row under FORCE, so it is lifted for these lines. Nobody else can look in between,
-- because all of this is one transaction that locks the tables.
alter table entry_references no force row level security;
alter table entry_languages no force row level security;
alter table entry_versions no force row level security;
alter table content_types no force row level security;
alter table content_fields no force row level security;

-- The document itself, and every component in it, as deep as they go.
insert into entry_references (project_id, entry_id, language, target_id, field_id, position)
select project_id, entry_id, language, target_id, field_id, row_number() over (partition by project_id, entry_id, language)
from (
    select o.project_id, o.entry_id, o.language, o.target_id, f.id as field_id
    from entry_languages l
    join entry_versions v on v.project_id = l.project_id and v.entry_id = l.entry_id and v.language = l.language and v.number = l.number
    cross join lateral (
        select v.document as part, l.type_id
        union all
        select p.part, t.id from jsonb_path_query(v.document, 'strict $.**') p (part)
        join content_types t on t.project_id = l.project_id and t.key = p.part ->> '_type'
    ) held
    join content_fields f on f.project_id = l.project_id and f.type_id = held.type_id and f.shape ->> 'kind' = 'reference'
    cross join lateral jsonb_array_elements_text(case jsonb_typeof(held.part -> f.slot)
        when 'array' then held.part -> f.slot when 'string' then jsonb_build_array(held.part -> f.slot) else '[]' end) chosen (id)
    join entry_references o on o.project_id = l.project_id and o.entry_id = l.entry_id and o.language = l.language and o.target_id::text = chosen.id
) found;
delete from entry_references o where field_id is null and exists (
    select 1 from entry_references n where n.project_id = o.project_id and n.entry_id = o.entry_id and n.language = o.language
    and n.target_id = o.target_id and n.field_id is not null);
-- Those of fields that nobody can find any more. The next save takes them away.
update entry_references r set position = -n.place
from (select ctid as place_at, row_number() over (partition by project_id, entry_id, language) as place from entry_references where position is null) n
where r.ctid = n.place_at;

alter table entry_references force row level security;
alter table entry_languages force row level security;
alter table entry_versions force row level security;
alter table content_types force row level security;
alter table content_fields force row level security;

alter table entry_references
    alter column position set not null,
    add primary key (project_id, entry_id, language, position),
    add foreign key (project_id, field_id) references content_fields (project_id, id) on delete cascade;
create unique index entry_references_once on entry_references (project_id, field_id, language, target_id) where once;
create index entry_references_field on entry_references (project_id, field_id);
grant update (once) on entry_references to rushwork_app;
