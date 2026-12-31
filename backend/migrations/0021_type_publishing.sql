-- Publishing a type gets a right of its own. Whoever could change types until now still can.
-- The owner of the tables sees no row under FORCE, so it is lifted for these lines. Nobody else can look in between,
-- because all of this is one transaction that locks the tables.
alter table role_permissions no force row level security;
alter table apps no force row level security;

insert into role_permissions (project_id, role_id, permission)
select project_id, role_id, 'types.publish' from role_permissions where permission = 'types.manage';
update apps set permissions = array_append(permissions, 'types.publish') where 'types.manage' = any (permissions);

alter table role_permissions force row level security;
alter table apps force row level security;

-- What content_types.values_changed_in was when somebody decided. An approval counts while it is still the same,
-- because later the version can show another value than the one that was approved.
alter table reviews add column values_changed_in integer not null default 0 check (values_changed_in >= 0);
grant update (values_changed_in) on reviews to rushwork_app;
