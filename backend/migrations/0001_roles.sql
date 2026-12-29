-- Three database roles, created by docker/postgres/roles.sh or by the person who runs the server:
--   rushwork_owner     runs migrations and owns the tables. Never used by the running server.
--   rushwork_app       the Studio API. Gets rights table by table, in the migration that adds the table.
--   rushwork_delivery  public delivery. Must never get rights on an account table.

do $$
declare
    missing text;
begin
    select string_agg(name, ', ') into missing
    from unnest(array['rushwork_app', 'rushwork_delivery']) as name
    where not exists (select 1 from pg_roles where rolname = name);

    if missing is not null then
        raise exception 'Create these database roles first: %', missing;
    end if;
end $$;

revoke all on schema public from public;
grant usage on schema public to rushwork_app, rushwork_delivery;

-- The server reads this at start to refuse a database that is older than its own code.
grant select on _sqlx_migrations to rushwork_app;
