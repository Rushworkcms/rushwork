//! Projects, people, websites and keys, each with the attacks from the threat list.
//! Run with: cargo test --test projects -- --ignored

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::{Answer, Browser, PASSWORD, Phone, Test, all_routes, token_in};
use rushwork::modules::projects::permission::Permission;
use serde_json::{Value, json};
use uuid::Uuid;

const NOBODY: &str = "00000000-0000-0000-0000-000000000000";

/// The owner of the server with a project called Example site.
async fn with_project() -> (Test, Browser, String) {
    let (test, mut owner) = Test::with_owner().await;
    let project = owner.project("Example site").await;
    (test, owner, project)
}

async fn invite(owner: &mut Browser, project: &str, email: &str, role: &str) -> Answer {
    let role = owner.role(project, role).await;
    owner
        .post(
            &format!("/projects/{project}/invitations"),
            json!({ "email": email, "role_id": role }),
        )
        .await
}

/// Someone with an account who joined through a real invitation.
async fn join(test: &Test, owner: &mut Browser, project: &str, email: &str, role: &str) -> Browser {
    let mut person = test.member(email).await;
    assert_eq!(invite(owner, project, email, role).await.status, 201);
    let answer = person
        .post(
            "/invitations/accept",
            json!({ "token": test.token().await }),
        )
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.body["project"], project);
    person
}

fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn every_project_route_with_wrong_project() {
    let (test, mut owner, project) = with_project().await;
    let deleted = owner.project("Gone").await;
    owner
        .write(
            "DELETE",
            &format!("/projects/{deleted}"),
            json!({ "name": "Gone" }),
        )
        .await;
    let mut stranger = test.member("stranger@example.com").await;

    let mut answers = Vec::new();
    for (method, path) in all_routes() {
        let Some(path) = path.strip_prefix("/api/v1") else {
            continue;
        };
        if !path.starts_with("/projects/{project}") {
            continue;
        }
        for slug in [project.as_str(), "no-such-project-abcd", &deleted] {
            let path = path.replace("{project}", slug);
            let path = path
                .split('/')
                .map(|part| if part.starts_with('{') { NOBODY } else { part })
                .collect::<Vec<_>>()
                .join("/");
            let mut answer = if method == "GET" {
                stranger.get(&path).await
            } else {
                stranger.write(&method, &path, json!({})).await
            };
            expect(&answer, 404, "not_found");
            answer.body["error"]["request_id"] = Value::Null;
            answers.push(answer.body);
        }
    }
    // The three cases cannot be told apart, on any route.
    answers.dedup();
    assert_eq!(answers.len(), 1, "{answers:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn things_of_another_project_are_not_found() {
    let (test, mut owner, project) = with_project().await;
    let other = owner.project("Other").await;
    let site = owner
        .post(
            &format!("/projects/{other}/websites"),
            json!({ "host": "www.example.com", "environment": "production" }),
        )
        .await;
    let key = create_key(&mut owner, &other, json!({})).await;
    let role = owner.role(&other, "Editor").await;
    let invitation = invite(&mut owner, &other, "new@example.com", "Editor").await;
    let environments = owner.get(&format!("/projects/{other}/environments")).await;

    let id = |answer: &Answer| answer.body["id"].as_str().unwrap().to_owned();
    let environment = environments.body["environments"][0]["id"].as_str().unwrap();
    // The same person owns both projects, so only the project in the address protects these.
    for (method, path) in [
        ("GET", format!("websites/{}", id(&site))),
        ("DELETE", format!("websites/{}", id(&site))),
        ("POST", format!("websites/{}/check", id(&site))),
        ("GET", format!("keys/{}", id(&key))),
        ("POST", format!("keys/{}/revoke", id(&key))),
        ("DELETE", format!("roles/{role}")),
        ("DELETE", format!("invitations/{}", id(&invitation))),
        ("POST", format!("environments/{environment}/archive")),
        ("GET", "websites/not-an-id".to_owned()),
    ] {
        let path = format!("/projects/{project}/{path}");
        let answer = if method == "GET" {
            owner.get(&path).await
        } else {
            owner.write(method, &path, json!({})).await
        };
        expect(&answer, 404, "not_found");
    }
    let me = owner.me().await;
    let answer = owner
        .write(
            "PATCH",
            &format!("/projects/{project}/members/{me}"),
            json!({ "role_id": role }),
        )
        .await;
    assert_eq!(answer.body["error"]["fields"]["role_id"], "unknown");
    drop(test);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn every_project_table_has_forced_row_security() {
    use sqlx::Row;
    let test = Test::new().await;
    let tables = test
        .as_owner(
            "select c.relname::text as name, c.relrowsecurity and c.relforcerowsecurity as forced,
                    has_column_privilege('rushwork_app', c.oid, 'project_id', 'update') as movable,
                    (select count(*) from pg_policy p where p.polrelid = c.oid and not p.polpermissive) as restrictive,
                    (select count(*) from pg_policy p where p.polrelid = c.oid and p.polname = 'in_project') as scoped
             from pg_class c join pg_attribute a on a.attrelid = c.oid and a.attname = 'project_id'
             where c.relkind in ('r', 'p') and c.relnamespace = 'public'::regnamespace order by 1",
        )
        .await;
    assert!(tables.len() > 7);
    for table in tables {
        let name: String = table.get("name");
        // The log is read by project in its own query, and outlives the project.
        if name == "audit_events" {
            continue;
        }
        assert!(
            table.get::<bool, _>("forced"),
            "{name} has no forced row security"
        );
        assert!(!table.get::<bool, _>("movable"), "a row of {name} can move");
        assert_eq!(table.get::<i64, _>("scoped"), 1, "{name}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn each_lock_holds_alone() {
    let (test, mut owner, project) = with_project().await;
    owner.project("Other").await;
    // The app role with a query that forgot its project.
    for sql in [
        "select count(*) from roles",
        "select count(*) from role_permissions",
        "select count(*) from project_members",
        "select count(*) from environments",
        "select count(*) from websites",
        "select count(*) from api_keys",
        "select count(*) from invitations",
        "select count(*) from languages",
    ] {
        assert_eq!(test.count(sql).await, 0, "{sql}");
    }
    let id: Uuid = sqlx::query_scalar("select id from projects where slug = $1")
        .bind(&project)
        .fetch_one(&test.database)
        .await
        .unwrap();
    let other: Uuid = sqlx::query_scalar("select id from projects where slug <> $1")
        .bind(&project)
        .fetch_one(&test.database)
        .await
        .unwrap();
    let mut db = test.database.begin().await.unwrap();
    sqlx::query("select set_config('rushwork.project', $1, true)")
        .bind(id.to_string())
        .execute(&mut *db)
        .await
        .unwrap();
    let seen: Vec<Uuid> = sqlx::query_scalar("select distinct project_id from roles")
        .fetch_all(&mut *db)
        .await
        .unwrap();
    assert_eq!(seen, [id]);
    let planted = sqlx::query(
        "insert into environments (project_id, id, kind) values ($1, uuidv7(), 'staging')",
    )
    .bind(other)
    .execute(&mut *db)
    .await
    .unwrap_err();
    assert_eq!(
        planted.as_database_error().unwrap().code().unwrap(),
        "42501"
    );
    drop(db);
    // The setting ended with the transaction, on the same connections.
    assert_eq!(test.count("select count(*) from roles").await, 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn roles_decide_and_count_from_the_next_request() {
    let (test, mut owner, project) = with_project().await;
    let mut viewer = join(&test, &mut owner, &project, "viewer@example.com", "Viewer").await;
    let base = format!("/projects/{project}");
    assert_eq!(
        viewer.get(&base).await.body["permissions"],
        json!(["project.read", "content.read"])
    );
    for path in [
        "/members",
        "/roles",
        "/invitations",
        "/websites",
        "/keys",
        "/activity",
    ] {
        expect(
            &viewer.get(&format!("{base}{path}")).await,
            403,
            "permission_denied",
        );
    }
    let rename = viewer
        .write("PATCH", &base, json!({ "name": "Mine" }))
        .await;
    expect(&rename, 403, "permission_denied");
    for (method, path) in [("POST", "/archive"), ("DELETE", "")] {
        let answer = viewer
            .write(
                method,
                &format!("{base}{path}"),
                json!({ "name": "Example site" }),
            )
            .await;
        expect(&answer, 403, "permission_denied");
    }
    // One line for each permission that was missing, however often it was tried.
    assert_eq!(
        test.count("select count(*) from audit_events where action = 'access.denied'")
            .await,
        5
    );

    let person = viewer.me().await;
    let developer = owner.role(&project, "Developer").await;
    let answer = owner
        .write(
            "PATCH",
            &format!("{base}/members/{person}"),
            json!({ "role_id": developer }),
        )
        .await;
    assert_eq!(answer.body["role"], "Developer", "{answer:?}");
    assert_eq!(viewer.get(&format!("{base}/keys")).await.status, 200);

    // Removed people lose the project on every device at once.
    let answer = owner
        .write("DELETE", &format!("{base}/members/{person}"), json!({}))
        .await;
    assert_eq!(answer.status, 204);
    expect(&viewer.get(&base).await, 404, "not_found");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn role_cannot_exceed_its_editor() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let all: Vec<_> = Permission::ALL.iter().map(|one| one.name()).collect();
    // Runs people, but may not touch websites, keys or content.
    let lead = json!({ "name": "Lead", "description": "", "permissions": ["members.read", "members.invite", "members.remove", "roles.manage"] });
    let answer = owner.post(&format!("{base}/roles"), lead).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let mut lead = join(&test, &mut owner, &project, "lead@example.com", "Lead").await;
    // This role can let others in, so it needs codes first.
    expect(
        &lead.get(&format!("{base}/members")).await,
        403,
        "two_step_required",
    );
    lead.add_phone().await;
    assert_eq!(lead.get(&format!("{base}/members")).await.status, 200);

    let me = lead.me().await;
    for name in ["Owner", "Admin", "Developer", "Editor"] {
        let role = owner.role(&project, name).await;
        let give = lead
            .write(
                "PATCH",
                &format!("{base}/members/{me}"),
                json!({ "role_id": role }),
            )
            .await;
        expect(&give, 403, "permission_denied");
        let invited = lead
            .post(
                &format!("{base}/invitations"),
                json!({ "email": "friend@example.com", "role_id": role }),
            )
            .await;
        expect(&invited, 403, "permission_denied");
        let change = json!({ "name": name, "description": "", "permissions": ["project.read"] });
        let changed = lead
            .write("PATCH", &format!("{base}/roles/{role}"), change)
            .await;
        let code = if name == "Owner" {
            "built_in"
        } else {
            "permission_denied"
        };
        assert_eq!(changed.code(), code, "{changed:?}");
        assert_ne!(
            lead.write("DELETE", &format!("{base}/roles/{role}"), json!({}))
                .await
                .status,
            204
        );
    }
    let strong = json!({ "name": "Strong", "description": "", "permissions": all });
    expect(
        &lead.post(&format!("{base}/roles"), strong).await,
        403,
        "permission_denied",
    );
    let own = owner.role(&project, "Lead").await;
    let more = json!({ "name": "Lead", "description": "", "permissions": ["members.read", "roles.manage", "keys.manage"] });
    let more = lead
        .write("PATCH", &format!("{base}/roles/{own}"), more)
        .await;
    expect(&more, 403, "permission_denied");
    let the_owner = owner.me().await;
    let answer = lead
        .write("DELETE", &format!("{base}/members/{the_owner}"), json!({}))
        .await;
    expect(&answer, 403, "permission_denied");

    // Codes stay on for as long as the role needs them.
    expect(
        &lead.post("/auth/mfa/disable", json!({})).await,
        409,
        "required_by_role",
    );
    let answer = lead.get("/account/security").await;
    assert_eq!(answer.body["two_step"]["required"], true);

    // Nobody becomes an owner through an invitation, not even by one.
    let invited = invite(&mut owner, &project, "friend@example.com", "Owner").await;
    expect(&invited, 403, "permission_denied");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn last_owner_survives_a_race() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let me = owner.me().await;
    let mine = format!("{base}/members/{me}");
    let editor = owner.role(&project, "Editor").await;
    expect(
        &owner.write("DELETE", &mine, json!({})).await,
        409,
        "last_owner",
    );
    let demote = owner
        .write("PATCH", &mine, json!({ "role_id": editor }))
        .await;
    expect(&demote, 409, "last_owner");

    let mut second = join(&test, &mut owner, &project, "second@example.com", "Editor").await;
    second.add_phone().await;
    let her = second.me().await;
    let role = owner.role(&project, "Owner").await;
    let answer = owner
        .write(
            "PATCH",
            &format!("{base}/members/{her}"),
            json!({ "role_id": role }),
        )
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");

    let theirs = format!("{base}/members/{her}");
    let (a, b) = tokio::join!(
        owner.write("DELETE", &mine, json!({})),
        second.write("DELETE", &theirs, json!({}))
    );
    let mut statuses = [a.status.as_u16(), b.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [204, 409], "{a:?} {b:?}");
    let owners = "select count(*) from project_members m join roles r on r.project_id = m.project_id and r.id = m.role_id where r.owner";
    assert_eq!(test.really(owners).await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_invitation_works_once_and_only_for_its_address() {
    let (test, mut owner, project) = with_project().await;
    let mut other = test.member("other@example.com").await;
    let mut invited = test.member("invited@example.com").await;

    invite(&mut owner, &project, "Invited@Example.com", "Editor").await;
    let token = test.token().await;
    let body = json!({ "token": token });

    let mut visitor = test.browser();
    let seen = visitor.post("/invitations/inspect", body.clone()).await;
    assert_eq!(
        (
            &seen.body["visitor"],
            &seen.body["address"],
            &seen.body["project"],
            &seen.body["role"]
        ),
        (
            &json!("sign_in"),
            &json!("In***@Example.com"),
            &json!("Example site"),
            &json!("Editor")
        )
    );
    expect(
        &visitor.post("/invitations/accept", body.clone()).await,
        401,
        "not_signed_in",
    );
    let seen = other.post("/invitations/inspect", body.clone()).await;
    assert_eq!(seen.body["visitor"], "other_address");
    expect(
        &other.post("/invitations/accept", body.clone()).await,
        409,
        "other_address",
    );

    let mut twice = invited.clone();
    let (a, b) = tokio::join!(
        invited.post("/invitations/accept", body.clone()),
        twice.post("/invitations/accept", body.clone())
    );
    let mut statuses = [a.status.as_u16(), b.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 410], "{a:?} {b:?}");
    let again = invite(&mut owner, &project, "invited@example.com", "Viewer").await;
    expect(&again, 409, "already_member");
    for wrong in ["", "abc", &"A".repeat(43)] {
        let answer = visitor
            .post("/invitations/inspect", json!({ "token": wrong }))
            .await;
        expect(&answer, 410, "link_invalid");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_invitation_creates_an_account_that_is_confirmed() {
    let (test, mut owner, project) = with_project().await;
    invite(&mut owner, &project, "new@example.com", "Editor").await;
    let token = test.token().await;
    let mut browser = test.browser();
    let seen = browser
        .post("/invitations/inspect", json!({ "token": token }))
        .await;
    assert_eq!(seen.body["visitor"], "new_account");
    let weak = json!({ "token": token, "name": "New Editor", "password": "short" });
    let refused = browser.post("/invitations/accept", weak).await;
    expect(&refused, 422, "invalid_fields");
    // A refused password does not cost the link.
    let good = json!({ "token": token, "name": "New Editor", "password": PASSWORD });
    let joined = browser.post("/invitations/accept", good).await;
    assert_eq!(joined.status, 200, "{joined:?}");
    let person = browser.get("/auth/session").await;
    assert_eq!(person.body["email_confirmed"], true);
    assert_eq!(
        browser.get(&format!("/projects/{project}")).await.status,
        200
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_invitation_never_outlives_the_rights_of_its_sender() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let mut admin = join(&test, &mut owner, &project, "admin@example.com", "Admin").await;
    admin.add_phone().await;
    let mut guest = test.member("guest@example.com").await;

    invite(&mut admin, &project, "guest@example.com", "Admin").await;
    let token = json!({ "token": test.token().await });
    // The sender becomes an editor, who may not invite.
    let (person, editor) = (admin.me().await, owner.role(&project, "Editor").await);
    let member = format!("{base}/members/{person}");
    owner
        .write("PATCH", &member, json!({ "role_id": editor }))
        .await;
    expect(
        &guest.post("/invitations/accept", token.clone()).await,
        410,
        "link_invalid",
    );

    let role = owner.role(&project, "Admin").await;
    owner
        .write("PATCH", &member, json!({ "role_id": role }))
        .await;
    assert_eq!(
        guest
            .post("/invitations/inspect", token.clone())
            .await
            .status,
        200
    );
    owner.write("DELETE", &member, json!({})).await;
    expect(
        &guest.post("/invitations/accept", token).await,
        410,
        "link_invalid",
    );

    // Cancelled, replaced by a newer one, and declined.
    let first = invite(&mut owner, &project, "guest@example.com", "Viewer").await;
    let old = json!({ "token": test.token().await });
    invite(&mut owner, &project, "guest@example.com", "Editor").await;
    let new = json!({ "token": test.token().await });
    expect(
        &guest.post("/invitations/inspect", old).await,
        410,
        "link_invalid",
    );
    let id = first.body["id"].as_str().unwrap();
    let gone = owner
        .write("DELETE", &format!("{base}/invitations/{id}"), json!({}))
        .await;
    expect(&gone, 404, "not_found");
    assert_eq!(
        guest.post("/invitations/decline", new.clone()).await.status,
        204
    );
    expect(
        &guest.post("/invitations/accept", new).await,
        410,
        "link_invalid",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn owners_need_codes_and_a_project_needs_an_owner_with_codes() {
    let (test, mut owner, project) = with_project().await;
    let mut person = test.member("you@example.com").await;
    let answer = person.post("/projects", json!({ "name": "Mine" })).await;
    expect(&answer, 403, "two_step_required");
    let mut admin = join(&test, &mut owner, &project, "admin@example.com", "Admin").await;
    expect(
        &admin.get(&format!("/projects/{project}")).await,
        403,
        "two_step_required",
    );
    // The list still shows it, and leaving still works.
    assert_eq!(
        admin.get("/projects").await.body["projects"][0]["role"],
        "Admin"
    );
    let me = admin.me().await;
    let left = admin
        .write(
            "DELETE",
            &format!("/projects/{project}/members/{me}"),
            json!({}),
        )
        .await;
    assert_eq!(left.status, 204);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn states_of_a_project() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let mut editor = join(&test, &mut owner, &project, "editor@example.com", "Editor").await;
    let key = create_key(&mut owner, &project, json!({})).await;
    let key = key.body["key"].as_str().unwrap();
    assert_eq!(read_key(&mut owner, key, None).await.status, 200);

    assert_eq!(
        owner.post(&format!("{base}/archive"), json!({})).await.body["state"],
        "archived"
    );
    assert_eq!(editor.get(&base).await.body["state"], "archived");
    let answer = owner.write("PATCH", &base, json!({ "name": "New" })).await;
    expect(&answer, 409, "project_archived");
    let answer = owner.post(&format!("{base}/environments"), json!({})).await;
    expect(&answer, 409, "project_archived");
    expect(&read_key(&mut owner, key, None).await, 401, "key_invalid");
    assert_eq!(
        owner.post(&format!("{base}/reopen"), json!({})).await.body["state"],
        "active"
    );
    assert_eq!(read_key(&mut owner, key, None).await.status, 200);

    // Only the owner of the server, and for others the address does not exist.
    let suspend = format!("/installation{base}/suspend");
    expect(&editor.post(&suspend, json!({})).await, 404, "not_found");
    expect(
        &editor.get("/installation/projects").await,
        404,
        "not_found",
    );
    assert_eq!(
        owner.post(&suspend, json!({})).await.body["state"],
        "suspended"
    );
    expect(&editor.get(&base).await, 403, "project_suspended");
    expect(&read_key(&mut owner, key, None).await, 401, "key_invalid");
    let open = format!("/installation{base}/open");
    assert_eq!(owner.post(&open, json!({})).await.body["state"], "active");
    assert_eq!(editor.get(&base).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn erased_only_after_30_days() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let mut editor = join(&test, &mut owner, &project, "editor@example.com", "Editor").await;
    invite(&mut owner, &project, "late@example.com", "Editor").await;
    create_key(&mut owner, &project, json!({})).await;
    test.send_mail().await;

    let wrong = owner
        .write("DELETE", &base, json!({ "name": "example" }))
        .await;
    assert_eq!(wrong.body["error"]["fields"]["name"], "other_name");
    test.as_owner("update sessions set checked_at = now() - interval '11 minutes' returning 1")
        .await;
    let stale = owner
        .write("DELETE", &base, json!({ "name": "Example site" }))
        .await;
    expect(&stale, 403, "step_up_required");
    test.as_owner("update sessions set checked_at = now() returning 1")
        .await;
    let deleted = owner
        .write("DELETE", &base, json!({ "name": "Example site" }))
        .await;
    assert_eq!(deleted.status, 200, "{deleted:?}");
    assert!(test.letter().await.contains("Example site was deleted"));
    assert_eq!(test.really("select count(*) from invitations").await, 0);

    expect(&owner.get(&base).await, 404, "not_found");
    assert_eq!(
        owner.get("/projects").await.body["deleted"][0]["slug"],
        project
    );
    assert_eq!(editor.get("/projects").await.body["deleted"], json!([]));
    expect(
        &editor.post(&format!("{base}/restore"), json!({})).await,
        404,
        "not_found",
    );
    assert_eq!(
        owner
            .post(&format!("{base}/restore"), json!({}))
            .await
            .status,
        200
    );
    assert_eq!(editor.get(&base).await.status, 200);

    // The job of the first deletion comes due, and finds a project that is alive.
    owner
        .write("DELETE", &base, json!({ "name": "Example site" }))
        .await;
    test.as_owner("update outbox_jobs set run_at = now() where kind = 'erase_project' returning 1")
        .await;
    test.send_mail().await;
    assert_eq!(test.count("select count(*) from projects").await, 1);
    test.as_owner("update projects set erase_at = now() - interval '1 second' returning 1")
        .await;
    expect(
        &owner.post(&format!("{base}/restore"), json!({})).await,
        404,
        "not_found",
    );
    test.as_owner("update outbox_jobs set run_at = now(), done_at = null, payload = jsonb_build_object('project', (select id from projects)) where kind = 'erase_project' returning 1").await;
    test.send_mail().await;
    let left = "select (select count(*) from projects) + (select count(*) from roles) + (select count(*) from role_permissions)
                + (select count(*) from project_members) + (select count(*) from invitations) + (select count(*) from environments)
                + (select count(*) from websites) + (select count(*) from api_keys) + (select count(*) from languages)
                + (select count(*) from content_types) + (select count(*) from content_fields) + (select count(*) from entries)
                + (select count(*) from entry_languages) + (select count(*) from entry_versions) + (select count(*) from entry_references)";
    assert_eq!(test.really(left).await, 0);
    let erased = "select count(*) from audit_events where action = 'project.erased'";
    assert_eq!(test.count(erased).await, 1);
}

async fn website(owner: &mut Browser, project: &str, host: &str) -> (String, String, String) {
    let answer = owner
        .post(
            &format!("/projects/{project}/websites"),
            json!({ "host": host, "environment": "production" }),
        )
        .await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let text = |name: &str| answer.body[name].as_str().unwrap().to_owned();
    (text("id"), text("record_name"), text("record_value"))
}

async fn state(owner: &mut Browser, project: &str, id: &str) -> Value {
    owner
        .get(&format!("/projects/{project}/websites/{id}"))
        .await
        .body
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_website_belongs_to_whoever_controls_its_dns() {
    let (test, mut owner, project) = with_project().await;
    let host = "www.example.com";
    let (id, name, value) = website(&mut owner, &project, " WWW.example.com. ").await;
    assert_eq!(name, "_rushwork-challenge.www.example.com");
    let same = json!({ "host": host, "environment": "development" });
    let same = owner
        .post(&format!("/projects/{project}/websites"), same)
        .await;
    expect(&same, 409, "already_added");

    // Checks again from a second connection of the worker each time.
    let check = async |owner: &mut Browser, project: &str, id: &str| {
        let answer = owner
            .post(
                &format!("/projects/{project}/websites/{id}/check"),
                json!({}),
            )
            .await;
        assert_eq!(answer.status, 202, "{answer:?}");
        test.send_mail().await;
        state(owner, project, id).await
    };
    test.send_mail().await;
    let now = state(&mut owner, &project, &id).await;
    assert_eq!(
        (&now["state"], &now["found"]),
        (&json!("waiting"), &json!("nothing"))
    );
    test.dns.texts(&name, &["v=spf1 -all"]);
    assert_eq!(check(&mut owner, &project, &id).await["found"], "other");
    let right = Some(rushwork::outgoing::Reply {
        texts: vec![value.clone()],
        signed: false,
    });
    test.dns.set(&name, vec![right.clone(), None]);
    assert_eq!(check(&mut owner, &project, &id).await["found"], "no_answer");
    let none = Some(rushwork::outgoing::Reply {
        texts: vec![],
        signed: false,
    });
    test.dns.set(&name, vec![right, none]);
    assert_eq!(check(&mut owner, &project, &id).await["found"], "disagree");

    // Another project claimed the name too, and proves it with its own record.
    let other = owner.project("Other").await;
    let (theirs, _, their_value) = website(&mut owner, &other, host).await;
    assert_ne!(value, their_value);
    // Its first look comes before its record is there, so the older project is asked first.
    test.send_mail().await;
    test.dns
        .texts(&name, &["something else", &value, &their_value]);
    assert_eq!(check(&mut owner, &project, &id).await["state"], "verified");
    assert!(
        test.letters()
            .iter()
            .any(|letter| letter.contains("Your website is verified"))
    );
    assert_eq!(check(&mut owner, &other, &theirs).await["state"], "taken");
    // The checked address is this computer, so nothing was contacted.
    assert_eq!(state(&mut owner, &project, &id).await["answers"], false);

    // No answer is not the same as gone.
    test.dns.set(&name, vec![None, None]);
    let now = check(&mut owner, &project, &id).await;
    assert_eq!(
        (&now["state"], &now["missing_since"]),
        (&json!("verified"), &Value::Null)
    );
    test.dns.texts(&name, &[&their_value]);
    let now = check(&mut owner, &project, &id).await;
    assert_eq!(now["state"], "verified");
    assert!(now["missing_since"].is_string());
    let refused = owner
        .post(
            &format!("/projects/{project}/websites/{id}/new-record"),
            json!({}),
        )
        .await;
    expect(&refused, 409, "still_verified");
    test.as_owner("update websites set missing_since = now() - interval '8 days' where state = 'verified' returning 1").await;
    test.dns.set(&name, vec![None, None]);
    assert_eq!(check(&mut owner, &project, &id).await["state"], "verified");
    test.dns.texts(&name, &[&their_value]);
    assert_eq!(check(&mut owner, &project, &id).await["state"], "ended");
    assert_eq!(
        check(&mut owner, &other, &theirs).await["state"],
        "verified"
    );

    // The old value proves nothing any more.
    let path = format!("/projects/{project}/websites/{id}");
    expect(
        &owner.post(&format!("{path}/check"), json!({})).await,
        409,
        "ended",
    );
    let again = owner.post(&format!("{path}/new-record"), json!({})).await;
    assert_ne!(again.body["record_value"], json!(value));
    test.dns.texts(&name, &[&value]);
    test.send_mail().await;
    assert_eq!(state(&mut owner, &project, &id).await["state"], "waiting");
    assert_eq!(owner.write("DELETE", &path, json!({})).await.status, 204);
}

async fn create_key(owner: &mut Browser, project: &str, change: Value) -> Answer {
    let mut body = json!({ "name": "Website, server", "kind": "secret", "environment": "production", "drafts": false, "lifetime": "180_days" });
    for (name, value) in change.as_object().unwrap() {
        body[name] = value.clone();
    }
    let answer = owner.post(&format!("/projects/{project}/keys"), body).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    answer
}

/// Without cookies, as a website would.
async fn read_key(browser: &mut Browser, key: &str, origin: Option<&str>) -> Answer {
    let mut request = Request::get("/delivery/v1/key").header(header::HOST, "cms.example.com");
    if !key.is_empty() {
        request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
    }
    if let Some(origin) = origin {
        request = request.header(header::ORIGIN, origin);
    }
    browser.send(request.body(Body::empty()).unwrap()).await
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn only_the_exact_origin_is_allowed() {
    let (test, mut owner, project) = with_project().await;
    let (id, name, value) = website(&mut owner, &project, "www.example.com").await;
    let public = create_key(&mut owner, &project, json!({ "kind": "public" })).await;
    let public = public.body["key"].as_str().unwrap();
    let local = create_key(
        &mut owner,
        &project,
        json!({ "kind": "public", "environment": "development" }),
    )
    .await;
    let local = local.body["key"].as_str().unwrap();
    let secret = create_key(&mut owner, &project, json!({ "drafts": true })).await;
    let secret = secret.body["key"].as_str().unwrap();

    let site = Some("https://www.example.com");
    expect(
        &read_key(&mut owner, public, site).await,
        403,
        "origin_not_allowed",
    );
    test.dns.texts(&name, &[&value]);
    test.send_mail().await;
    assert_eq!(state(&mut owner, &project, &id).await["state"], "verified");
    let good = read_key(&mut owner, public, site).await;
    assert_eq!(good.status, 200, "{good:?}");
    assert_eq!(
        good.headers["access-control-allow-origin"],
        "https://www.example.com"
    );
    assert_eq!(good.headers["vary"], "Origin");
    assert!(
        !good
            .headers
            .contains_key("access-control-allow-credentials")
    );

    for origin in [
        "http://www.example.com",
        "https://www.example.com:8443",
        "https://example.com",
        "https://a.www.example.com",
        "https://www.example.com.evil.net",
        "https://WWW.example.com",
        "http://localhost:3000",
        "null",
        "",
    ] {
        let answer = read_key(&mut owner, public, Some(origin)).await;
        expect(&answer, 403, "origin_not_allowed");
        assert!(
            !answer.headers.contains_key("access-control-allow-origin"),
            "{origin}"
        );
    }
    assert_eq!(
        read_key(&mut owner, local, Some("http://localhost:3000"))
            .await
            .status,
        200
    );
    expect(
        &read_key(&mut owner, local, site).await,
        403,
        "origin_not_allowed",
    );
    // A secret key in a web page has leaked, even on the right website.
    expect(
        &read_key(&mut owner, secret, site).await,
        403,
        "browser_refused",
    );
    assert_eq!(
        read_key(&mut owner, secret, None).await.body["drafts"],
        true
    );

    let mut request = Request::options("/delivery/v1/key")
        .body(Body::empty())
        .unwrap();
    request
        .headers_mut()
        .insert(header::ORIGIN, "https://www.example.com".parse().unwrap());
    let answer = owner.send(request).await;
    assert_eq!(
        (
            answer.status.as_u16(),
            answer.headers["access-control-allow-origin"]
                .to_str()
                .unwrap()
        ),
        (204, "*")
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn wrong_ended_and_revoked_keys_look_the_same() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}/keys");
    let created = create_key(&mut owner, &project, json!({})).await;
    let (id, key) = (
        created.body["id"].as_str().unwrap(),
        created.body["key"].as_str().unwrap(),
    );
    let answer = read_key(&mut owner, key, None).await;
    assert_eq!(
        (
            &answer.body["project"],
            &answer.body["environment"],
            &answer.body["kind"]
        ),
        (
            &json!("Example site"),
            &json!("production"),
            &json!("secret")
        )
    );
    // Never shown again.
    let list = owner.get(&base).await;
    assert!(
        !list.text.contains(key) && list.text.contains(&format!("{}...", &key[..15])),
        "{list:?}"
    );
    assert!(!owner.get(&format!("{base}/{id}")).await.text.contains(key));
    assert!(list.body["keys"][0]["last_used_at"].is_string());

    // The old key works on for an hour, and a new one never lives longer than was chosen.
    let replaced = owner
        .post(
            &format!("{base}/{id}/replace"),
            json!({ "old_key_works": "1_hour" }),
        )
        .await;
    assert_eq!(replaced.status, 201, "{replaced:?}");
    let new = replaced.body["key"].as_str().unwrap();
    assert_eq!(read_key(&mut owner, key, None).await.status, 200);
    assert_eq!(read_key(&mut owner, new, None).await.status, 200);
    test.as_owner("update api_keys set ends_at = now() - interval '1 second' where ends_at < now() + interval '2 hours' returning 1").await;

    let revoked = replaced.body["id"].as_str().unwrap();
    assert_eq!(
        owner
            .post(&format!("{base}/{revoked}/revoke"), json!({}))
            .await
            .status,
        204
    );
    let unknown = rushwork::modules::api_keys::secret::Key::random(
        rushwork::modules::api_keys::dto::Kind::Secret,
    )
    .unwrap()
    .text();
    let cut = &key[..key.len() - 1];
    let mut answers = Vec::new();
    for wrong in [key, new, new, &unknown, cut, "", "x"] {
        let mut answer = read_key(&mut owner, wrong, None).await;
        expect(&answer, 401, "key_invalid");
        answer.body["error"]["request_id"] = Value::Null;
        answers.push(answer.body);
    }
    answers.dedup();
    assert_eq!(answers.len(), 1);
    // Used twice after it was revoked, logged once an hour.
    let used = "select count(*) from audit_events where action = 'key.revoked_used'";
    assert_eq!(test.count(used).await, 1);

    // A key in the address is never read, and a cookie opens nothing here.
    let request = Request::get(format!("/delivery/v1/key?key={new}"))
        .body(Body::empty())
        .unwrap();
    expect(&owner.send(request).await, 401, "key_invalid");
    let drafts = json!({ "name": "a", "kind": "public", "environment": "production", "drafts": true, "lifetime": "no_end" });
    let answer = owner.post(&base, drafts).await;
    assert_eq!(answer.body["error"]["fields"]["drafts"], "only_secret");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn staging_stops_its_keys_when_archived() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}/environments");
    let all = owner.post(&base, json!({})).await;
    assert_eq!(all.status, 201);
    let find = |all: &Answer, kind: &str| {
        let list = all.body["environments"].as_array().unwrap();
        let one = list.iter().find(|one| one["kind"] == kind).unwrap();
        one["id"].as_str().unwrap().to_owned()
    };
    let (staging, production) = (find(&all, "staging"), find(&all, "production"));
    expect(&owner.post(&base, json!({})).await, 409, "already_exists");
    let answer = owner
        .post(&format!("{base}/{production}/archive"), json!({}))
        .await;
    expect(&answer, 409, "always_there");
    let key = create_key(&mut owner, &project, json!({ "environment": "staging" })).await;
    let key = key.body["key"].as_str().unwrap();
    assert_eq!(read_key(&mut owner, key, None).await.status, 200);
    owner
        .post(&format!("{base}/{staging}/archive"), json!({}))
        .await;
    expect(&read_key(&mut owner, key, None).await, 401, "key_invalid");
    let body = json!({ "name": "a", "kind": "secret", "environment": "staging", "drafts": false, "lifetime": "90_days" });
    expect(
        &owner.post(&format!("/projects/{project}/keys"), body).await,
        409,
        "environment_archived",
    );
    owner
        .post(&format!("{base}/{staging}/reopen"), json!({}))
        .await;
    assert_eq!(read_key(&mut owner, key, None).await.status, 200);
    drop(test);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn keys_and_invitation_links_are_not_in_the_database() {
    use sqlx::Row;
    let (test, mut owner, project) = with_project().await;
    let key = create_key(&mut owner, &project, json!({})).await;
    let key = key.body["key"].as_str().unwrap().to_owned();
    invite(&mut owner, &project, "new@example.com", "Editor").await;
    let token = token_in(&test.letter().await);
    read_key(&mut owner, &key, None).await;
    let rows = test
        .as_owner(
            "select query_to_xml(format('select * from %I', relname), true, false, '')::text as dump
             from pg_class where relkind = 'r' and relnamespace = 'public'::regnamespace",
        )
        .await;
    let dump: String = rows
        .iter()
        .map(|row| row.get::<String, _>("dump"))
        .collect();
    assert!(dump.contains("Example site"));
    // The first 8 characters are there on purpose.
    for secret in [&key[15..], &token] {
        assert!(!dump.contains(secret));
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn owners_hear_when_a_key_ends_soon() {
    let (test, mut owner, project) = with_project().await;
    create_key(&mut owner, &project, json!({ "lifetime": "90_days" })).await;
    let waiting =
        "select count(*) from outbox_jobs where kind = 'warn_about_key' and done_at is null";
    assert_eq!(test.count(waiting).await, 2);
    test.as_owner(
        "update outbox_jobs set run_at = now() where kind = 'warn_about_key' returning 1",
    )
    .await;
    test.as_owner("update api_keys set ends_at = now() + interval '14 days' returning 1")
        .await;
    test.send_mail().await;
    assert!(
        test.letters()
            .iter()
            .any(|letter| letter.contains("ends in 14 days"))
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_sign_in_page_changes_only_for_the_server_owner() {
    let (test, mut owner) = Test::with_owner().await;
    let body = json!({ "name": "North", "sentence": "Our content.", "layout": "centered" });
    let mut person = test.member("you@example.com").await;
    let path = "/installation/sign-in-page";
    expect(
        &person.write("PATCH", path, body.clone()).await,
        404,
        "not_found",
    );
    assert_eq!(
        owner.write("PATCH", path, body).await.body["layout"],
        "centered"
    );
    assert_eq!(test.browser().get(path).await.body["name"], "North");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_second_device_reaches_the_project_only_with_a_code() {
    let test = Test::new().await;
    let mut owner = test.set_up().await;
    let phone: Phone = owner.add_phone().await;
    let project = owner.project("Example site").await;
    let mut other = test.browser();
    other.type_password("owner@example.com").await;
    expect(
        &other.get(&format!("/projects/{project}")).await,
        401,
        "not_signed_in",
    );
    assert_eq!(other.type_code(&phone.code(0)).await.status, 200);
    assert_eq!(other.get(&format!("/projects/{project}")).await.status, 200);
}
