-- Files, DNS servers and websites can take minutes. They wait in a lane of their own, so no email waits for them.
alter table outbox_jobs drop constraint outbox_jobs_lane_check;
alter table outbox_jobs add constraint outbox_jobs_lane_check check (lane in ('main', 'webhooks', 'slow'));
update outbox_jobs set lane = 'slow'
where kind in ('check_media', 'tidy_upload', 'erase_files', 'check_website', 'check_answer')
  and done_at is null and failed_at is null;

-- Who holds the job. A worker that took too long finds another one here, and can no longer finish it.
alter table outbox_jobs add column leased_by uuid;

-- The list of projects shows the name of your own role in each, before one of them is opened.
create policy own_role on roles for select to rushwork_app
    using (exists (select 1 from project_members m
                   where m.project_id = roles.project_id and m.role_id = roles.id and m.user_id = (select current_person())));

-- Row security shows the members of one project at a time. This opens a project for the count only, and closes it again.
create function members_in(project uuid) returns bigint language plpgsql as $$
declare
    before text := coalesce(current_setting('rushwork.project', true), '');
    found bigint;
begin
    perform set_config('rushwork.project', project::text, true);
    select count(*) into found from project_members m where m.project_id = project;
    perform set_config('rushwork.project', before, true);
    return found;
end $$;
