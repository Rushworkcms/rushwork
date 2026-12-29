-- Pictures and other files. The files themselves are in the object storage.
create table media (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    -- What people see. It can change. The address of the file does not.
    name text not null check (char_length(name) between 1 and 160),
    file_name text not null check (file_name ~ '^[a-z0-9-]{1,60}$'),
    -- Random, so nobody finds a file by trying addresses.
    folder text not null check (folder ~ '^[a-f0-9]{32}$'),
    -- waiting: not uploaded yet. checking: the worker looks at it. ready: websites may use it. refused: see problem.
    state text not null default 'waiting' check (state in ('waiting', 'checking', 'ready', 'refused')),
    problem text,
    bytes bigint not null check (bytes > 0),
    kind text check (kind in ('image', 'video', 'audio', 'file')),
    content_type text,
    extension text check (extension ~ '^[a-z0-9]{2,5}$'),
    width integer,
    height integer,
    -- The widths of the smaller copies.
    sizes integer[] not null default '{}',
    -- What the picture shows, by language.
    descriptions jsonb not null default '{}' check (jsonb_typeof(descriptions) = 'object'),
    uploaded_at timestamptz not null default now(),
    uploaded_by uuid,
    primary key (project_id, id),
    check (state <> 'ready' or (kind is not null and content_type is not null and extension is not null)),
    check ((state = 'refused') = (problem is not null))
);
create index media_newest on media (project_id, uploaded_at desc, id desc) where state = 'ready';

-- What the newest version of an entry shows, so that no file in use is deleted by accident.
create table entry_media (
    project_id uuid not null,
    entry_id uuid not null,
    language text not null,
    media_id uuid not null,
    primary key (project_id, entry_id, language, media_id),
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade,
    foreign key (project_id, media_id) references media (project_id, id) on delete cascade
);
create index entry_media_media on entry_media (project_id, media_id);

do $$
declare
    name text;
begin
    foreach name in array array['media', 'entry_media'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert, delete on %I to rushwork_app', name);
    end loop;
end $$;
grant update (name, state, problem, bytes, kind, content_type, extension, width, height, sizes, descriptions) on media to rushwork_app;
