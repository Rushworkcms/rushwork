-- What websites get: a frozen copy for one environment, made when somebody publishes.
-- Later saves do not touch it. The delivery role can read this table and no draft.
create table published_documents (
    project_id uuid not null,
    environment_id uuid not null,
    entry_id uuid not null,
    language text not null,
    type_id uuid not null,
    -- The version it was made from.
    number integer not null check (number > 0),
    slug text,
    document jsonb not null check (jsonb_typeof(document) = 'object'),
    -- Stays the same when a newer version replaces the first one.
    first_published_at timestamptz not null default now(),
    published_at timestamptz not null default now(),
    published_by uuid,
    primary key (project_id, environment_id, entry_id, language),
    foreign key (project_id, environment_id) references environments (project_id, id) on delete cascade,
    foreign key (project_id, entry_id) references entries (project_id, id) on delete cascade,
    foreign key (project_id, language) references languages (project_id, code)
);
create unique index published_slug on published_documents (project_id, environment_id, type_id, language, slug) where slug is not null;
create index published_newest on published_documents (project_id, type_id, language, first_published_at desc, entry_id);
create index published_entry on published_documents (project_id, entry_id);

-- What the published copies show, so that no file on a website is deleted by accident.
create table published_media (
    project_id uuid not null,
    environment_id uuid not null,
    entry_id uuid not null,
    language text not null,
    media_id uuid not null,
    primary key (project_id, environment_id, entry_id, language, media_id),
    foreign key (project_id, environment_id, entry_id, language)
        references published_documents (project_id, environment_id, entry_id, language) on delete cascade,
    foreign key (project_id, media_id) references media (project_id, id) on delete cascade
);
create index published_media_media on published_media (project_id, media_id);

-- Where drafts can be looked at: the website of an environment, and the place of an entry on it.
alter table environments add column preview_origin text check (char_length(preview_origin) <= 300);
alter table content_types add column preview_path text check (preview_path like '/%' and char_length(preview_path) <= 200);
grant update (preview_origin) on environments to rushwork_app;
grant update (preview_path) on content_types to rushwork_app;

do $$
declare
    name text;
begin
    foreach name in array array['published_documents', 'published_media'] loop
        execute format('alter table %I enable row level security', name);
        execute format('alter table %I force row level security', name);
        execute format('create policy in_project on %I to rushwork_app
                        using (project_id = (select current_project())) with check (project_id = (select current_project()))', name);
        execute format('grant select, insert, delete on %I to rushwork_app', name);
    end loop;
    -- The delivery role reads the shape, never an entry or a version.
    foreach name in array array['published_documents', 'languages', 'content_types', 'content_fields', 'media'] loop
        execute format('create policy delivery on %I for select to rushwork_delivery using (project_id = (select current_project()))', name);
    end loop;
end $$;
grant update (number, slug, document, published_at, published_by) on published_documents to rushwork_app;
grant select (project_id, environment_id, entry_id, language, type_id, number, slug, document, first_published_at, published_at)
    on published_documents to rushwork_delivery;
grant select on languages, content_types, content_fields to rushwork_delivery;
grant select (project_id, id, name, file_name, folder, state, bytes, kind, content_type, extension, width, height, sizes, descriptions, uploaded_at)
    on media to rushwork_delivery;
