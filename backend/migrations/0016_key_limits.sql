-- What a stolen key could still do: how often it may ask, and from where.
-- The highest number is a rule of the server and can change, so only the server knows it.
alter table api_keys add column per_minute integer not null default 600 check (per_minute > 0);
-- Empty means every address. A public key is used by visitors, so a list would lock them out.
alter table api_keys add column networks inet[] not null default '{}'
    check (cardinality(networks) <= 20 and (kind = 'secret' or cardinality(networks) = 0));
grant update (per_minute, networks) on api_keys to rushwork_app;
grant select (per_minute, networks) on api_keys to rushwork_delivery;

-- Which files the published copies show, so that a file can be asked for by its ID and an unused one is not found.
create policy delivery on published_media for select to rushwork_delivery using (project_id = (select current_project()));
grant select (project_id, environment_id, media_id) on published_media to rushwork_delivery;
