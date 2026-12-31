-- Folders, private files, earlier versions and a trash for media.

create table media_folders (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    -- Empty for a folder at the top.
    parent_id uuid,
    name text not null check (char_length(name) between 1 and 80),
    created_at timestamptz not null default now(),
    created_by uuid,
    primary key (project_id, id),
    -- A folder with others in it is never deleted. They move up first.
    foreign key (project_id, parent_id) references media_folders (project_id, id),
    check (parent_id is distinct from id)
);
create unique index media_folders_name on media_folders
    (project_id, coalesce(parent_id, '00000000-0000-0000-0000-000000000000'), lower(name));
create index media_folders_parent on media_folders (project_id, parent_id);

-- What exists has an address that websites use, so it stays public. New files start private.
alter table media
    add column visibility text not null default 'public' check (visibility in ('private', 'public')),
    add column folder_id uuid,
    -- Set while it is the new content for another file. Nobody sees it in a list.
    add column replaces uuid,
    -- What websites may show below a picture, by language.
    add column captions jsonb not null default '{}' check (jsonb_typeof(captions) = 'object'),
    -- For the people in the project. Websites never get it.
    add column note text not null default '' check (char_length(note) <= 2000),
    add column tags text[] not null default '{}' check (cardinality(tags) <= 20),
    -- Counts the changes, so nobody overwrites what somebody else just wrote.
    add column revision integer not null default 1,
    -- Of the file as it was uploaded.
    add column sha256 text check (sha256 ~ '^[a-f0-9]{64}$'),
    -- When the virus scanner found nothing. Empty when it never looked.
    add column scanned_at timestamptz,
    -- Since when the scanner does not answer.
    add column waits_since timestamptz,
    add column seconds integer check (seconds >= 0),
    -- Whether a still picture of the video lies beside it.
    add column poster boolean not null default false,
    -- The storage's name for an upload in parts.
    add column upload_id text check (char_length(upload_id) <= 1024),
    add column deleted_at timestamptz,
    add column deleted_by uuid,
    add column erase_at timestamptz,
    add constraint media_folder foreign key (project_id, folder_id) references media_folders (project_id, id),
    add constraint media_in_trash check ((deleted_at is null) = (erase_at is null));
alter table media alter column visibility set default 'private';

-- Refused files are in no list, except those in the trash.
drop index media_newest;
create index media_newest on media (project_id, uploaded_at desc, id desc)
    where state = 'ready' and deleted_at is null and replaces is null;
create index media_name on media (project_id, lower(name), id)
    where state = 'ready' and deleted_at is null and replaces is null;
create index media_folder_id on media (project_id, folder_id);
create index media_replaces on media (project_id, replaces) where replaces is not null;
create index media_trash on media (project_id, deleted_at desc) where deleted_at is not null;

-- What a file held before it was replaced. The address of an old version stays until it is erased.
create table media_versions (
    project_id uuid not null references projects on delete cascade,
    id uuid not null,
    media_id uuid not null,
    visibility text not null check (visibility in ('private', 'public')),
    file_name text not null,
    folder text not null,
    bytes bigint not null check (bytes > 0),
    copy_bytes bigint not null check (copy_bytes >= 0),
    kind text not null check (kind in ('image', 'video', 'audio', 'file')),
    content_type text not null,
    extension text not null,
    width integer,
    height integer,
    sizes integer[] not null,
    seconds integer,
    poster boolean not null,
    sha256 text,
    scanned_at timestamptz,
    uploaded_at timestamptz not null,
    uploaded_by uuid,
    replaced_at timestamptz not null default now(),
    replaced_by uuid,
    erase_at timestamptz not null,
    primary key (project_id, id),
    -- The files in the storage go first, so a file is never erased while it still has versions.
    foreign key (project_id, media_id) references media (project_id, id)
);
create index media_versions_media on media_versions (project_id, media_id, replaced_at desc);

-- A file lies in the private or in the public bucket. It is copied before the transaction that switches it,
-- into a folder that was never used. Whatever no transaction took is erased when its time is over.
create table media_moves (
    project_id uuid not null references projects on delete cascade,
    folder text not null check (folder ~ '^[a-f0-9]{32}$'),
    from_folder text not null,
    public boolean not null,
    files text[] not null,
    copied boolean not null default false,
    ends_at timestamptz not null,
    primary key (project_id, folder)
);
create index media_moves_from on media_moves (project_id, from_folder);

do $$
declare
    name text;
begin
    foreach name in array array['media_folders', 'media_versions', 'media_moves'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert, delete on %I to rushwork_app', name);
    end loop;
end $$;
grant update (parent_id, name) on media_folders to rushwork_app;
grant update (visibility, folder) on media_versions to rushwork_app;
grant update (copied) on media_moves to rushwork_app;
grant update (visibility, folder_id, file_name, folder, captions, note, tags, revision, sha256, scanned_at, waits_since, seconds, poster,
              upload_id, deleted_at, deleted_by, erase_at, uploaded_at, uploaded_by) on media to rushwork_app;
grant select (visibility, replaces, captions, seconds, poster, deleted_at) on media to rushwork_delivery;

-- Changing, replacing and opening files get rights of their own. Whoever could do it until now still can.
-- The owner of the tables sees no row under FORCE, so it is lifted for these lines, inside one transaction that locks them.
alter table role_permissions no force row level security;
alter table apps no force row level security;

insert into role_permissions (project_id, role_id, permission)
select p.project_id, p.role_id, new.permission
from role_permissions p cross join (values ('media.edit'), ('media.replace')) new (permission)
where p.permission = 'media.upload'
on conflict do nothing;

insert into role_permissions (project_id, role_id, permission)
select p.project_id, p.role_id, 'media.open'
from role_permissions p join role_permissions o on o.project_id = p.project_id and o.role_id = p.role_id and o.permission = 'content.publish'
where p.permission = 'media.upload'
on conflict do nothing;

update apps set permissions = permissions || array['media.edit', 'media.replace']
    || case when 'content.publish' = any (permissions) then array['media.open'] else '{}' end
where 'media.upload' = any (permissions) and removed_at is null;

alter table role_permissions force row level security;
alter table apps force row level security;
