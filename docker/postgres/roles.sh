#!/bin/sh
# Runs once, when the database folder is still empty.
set -eu

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
  -v owner="$RUSHWORK_OWNER_PASSWORD" -v app="$RUSHWORK_APP_PASSWORD" -v delivery="$RUSHWORK_DELIVERY_PASSWORD" <<'SQL'
create role rushwork_owner login password :'owner';
create role rushwork_app login password :'app';
create role rushwork_delivery login password :'delivery';
create database rushwork owner rushwork_owner;
revoke all on database rushwork from public;
grant connect on database rushwork to rushwork_app, rushwork_delivery;
\connect rushwork
alter schema public owner to rushwork_owner;
SQL
