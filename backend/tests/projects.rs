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
        ("PATCH", format!("websites/{}", id(&site))),
        ("DELETE", format!("websites/{}", id(&site))),
        ("POST", format!("websites/{}/check", id(&site))),
        ("GET", format!("keys/{}", id(&key))),
        ("POST", format!("keys/{}/revoke", id(&key))),
        ("DELETE", format!("roles/{role}")),
        ("DELETE", format!("invitations/{}", id(&invitation))),
        ("GET", format!("environments/{environment}")),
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
        // The worker takes the waiting work of all projects, and PostgreSQL itself fills in whose it is.
        if name == "audit_events" || name == "outbox_jobs" {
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
        "select count(*) from project_settings",
        "select count(*) from app_environments",
        "select count(*) from project_limits",
        "select count(*) from project_usage",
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
    // The list of projects names a person and no project. That opens their own rows and nobody else's.
    join(&test, &mut owner, &project, "viewer@example.com", "Viewer").await;
    let viewer: Uuid =
        sqlx::query_scalar("select id from users where email = 'viewer@example.com'")
            .fetch_one(&test.database)
            .await
            .unwrap();
    let mut db = test.database.begin().await.unwrap();
    sqlx::query("select set_config('rushwork.person', $1, true)")
        .bind(viewer.to_string())
        .execute(&mut *db)
        .await
        .unwrap();
    let own: Vec<(Uuid, Uuid)> = sqlx::query_as("select project_id, user_id from project_members")
        .fetch_all(&mut *db)
        .await
        .unwrap();
    assert_eq!(own, [(id, viewer)]);
    let roles: Vec<(Uuid, String)> = sqlx::query_as("select project_id, name from roles")
        .fetch_all(&mut *db)
        .await
        .unwrap();
    assert_eq!(roles, [(id, "Viewer".to_owned())]);
    drop(db);
    // Both settings ended with their transactions, on the same connections.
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

/// The project names its environments itself, so that no page has to count for them. Both answers have to agree.
async fn places(owner: &mut Browser, project: &str) -> Value {
    let short = owner.get(&format!("/projects/{project}")).await.body["environments"].clone();
    let list = owner
        .get(&format!("/projects/{project}/environments"))
        .await;
    let list = list.body["environments"].as_array().unwrap().iter();
    let same = list
        .map(|one| json!({ "id": one["id"], "kind": one["kind"], "archived_at": one["archived_at"], "preview_works": one["preview_works"] }));
    assert_eq!(short, same.collect::<Value>());
    short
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
    let short = places(&mut owner, &project).await;
    assert_eq!(short[1]["kind"], "staging");
    assert!(short[1]["archived_at"].is_string(), "{short:?}");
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

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn inviting_needs_a_fresh_check() {
    let (test, mut owner, project) = with_project().await;
    test.as_owner("update sessions set checked_at = now() - interval '11 minutes'")
        .await;
    let answer = invite(&mut owner, &project, "new@example.com", "Admin").await;
    expect(&answer, 403, "step_up_required");
    assert_eq!(test.really("select count(*) from invitations").await, 0);
    test.as_owner("update sessions set checked_at = now()")
        .await;
    let answer = invite(&mut owner, &project, "new@example.com", "Admin").await;
    assert_eq!(answer.status, 201, "{answer:?}");
}

/// Every change inside a project, with a body that is fine as far as it can be read without the database.
fn changes() -> Vec<(&'static str, &'static str, Value)> {
    let tomorrow = (time::OffsetDateTime::now_utc() + time::Duration::DAY)
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let nothing = json!({});
    let program = json!({ "name": "Translator", "permissions": ["content.read"] });
    let role = json!({ "name": "Writer", "description": "", "permissions": [] });
    let hook = json!({ "name": "Website", "url": "https://www.example.com/", "environment": "production", "events": ["entry.published"] });
    let version = json!({ "language": "en", "number": 1 });
    let place = json!({ "environment": "production", "language": "en" });
    let field = json!({ "key": "headline", "name": "Headline", "shape": { "kind": "text" } });
    vec![
        ("PATCH", "", json!({ "name": "Renamed" })),
        (
            "PATCH",
            "/settings",
            json!({ "content": { "value": { "needs_review": true } } }),
        ),
        ("POST", "/apps", program.clone()),
        ("PATCH", "/apps/{app_id}", program),
        ("DELETE", "/apps/{app_id}", nothing.clone()),
        ("POST", "/apps/{app_id}/new-token", nothing.clone()),
        (
            "POST",
            "/entries",
            json!({ "type": "article", "document": {} }),
        ),
        (
            "POST",
            "/entries/check",
            json!({ "type": "article", "language": "en", "document": {} }),
        ),
        ("DELETE", "/entries/{entry_id}", nothing.clone()),
        (
            "POST",
            "/entries/{entry_id}/document",
            json!({ "language": "en", "number": 1, "document": {} }),
        ),
        (
            "POST",
            "/entries/{entry_id}/plans",
            json!({ "action": "unpublish", "environment": "production", "language": "en", "at": tomorrow }),
        ),
        ("POST", "/entries/{entry_id}/preview", place.clone()),
        (
            "POST",
            "/entries/{entry_id}/publish",
            json!({ "environment": "production", "language": "en", "number": 1 }),
        ),
        ("POST", "/entries/{entry_id}/restore", nothing.clone()),
        ("POST", "/entries/{entry_id}/review", version),
        (
            "POST",
            "/entries/{entry_id}/review/decision",
            json!({ "language": "en", "number": 1, "decision": "approved" }),
        ),
        ("POST", "/entries/{entry_id}/unpublish", place),
        ("POST", "/environments", nothing.clone()),
        ("PATCH", "/environments/{environment_id}", nothing.clone()),
        (
            "POST",
            "/environments/{environment_id}/archive",
            nothing.clone(),
        ),
        (
            "POST",
            "/environments/{environment_id}/reopen",
            nothing.clone(),
        ),
        (
            "POST",
            "/environments/{environment_id}/promotions",
            json!({ "id": NOBODY, "from": "development", "entries": [NOBODY], "seen": "" }),
        ),
        (
            "POST",
            "/environments/{environment_id}/promotions/check",
            json!({ "from": "development", "entries": [NOBODY] }),
        ),
        (
            "PATCH",
            "/fields/{field_id}",
            json!({ "name": "Headline", "shape": { "kind": "text" } }),
        ),
        ("POST", "/fields/{field_id}/restore", nothing.clone()),
        ("POST", "/fields/{field_id}/retire", nothing.clone()),
        (
            "POST",
            "/invitations",
            json!({ "email": "new@example.com", "role_id": NOBODY }),
        ),
        ("DELETE", "/invitations/{invitation_id}", nothing.clone()),
        (
            "POST",
            "/keys",
            json!({ "name": "Server", "kind": "secret", "environment": "production", "drafts": false, "lifetime": "180_days" }),
        ),
        (
            "POST",
            "/keys/{key_id}/replace",
            json!({ "old_key_works": "1_day" }),
        ),
        ("POST", "/keys/{key_id}/revoke", nothing.clone()),
        (
            "PATCH",
            "/keys/{key_id}",
            json!({ "per_minute": 60, "networks": [] }),
        ),
        (
            "POST",
            "/explorer/pass",
            json!({ "environment": "production" }),
        ),
        ("POST", "/languages", json!({ "code": "de" })),
        ("DELETE", "/languages/{language}", nothing.clone()),
        ("POST", "/media", json!({ "name": "a.jpg", "bytes": 100 })),
        ("POST", "/media/folders", json!({ "name": "Harbour" })),
        (
            "PATCH",
            "/media/folders/{folder_id}",
            json!({ "name": "Harbour" }),
        ),
        ("DELETE", "/media/folders/{folder_id}", nothing.clone()),
        (
            "POST",
            "/media/bulk",
            json!({ "action": "trash", "ids": [NOBODY] }),
        ),
        ("DELETE", "/media/{media_id}", nothing.clone()),
        ("PATCH", "/media/{media_id}", json!({ "name": "b.jpg" })),
        ("POST", "/media/{media_id}/parts", json!({ "number": 1 })),
        ("POST", "/media/{media_id}/uploaded", nothing.clone()),
        (
            "POST",
            "/media/{media_id}/visibility",
            json!({ "visibility": "public" }),
        ),
        ("POST", "/media/{media_id}/restore", nothing.clone()),
        ("POST", "/media/{media_id}/erase", nothing.clone()),
        ("POST", "/media/{media_id}/scan", nothing.clone()),
        (
            "POST",
            "/media/{media_id}/replace",
            json!({ "with": NOBODY }),
        ),
        (
            "DELETE",
            "/media/{media_id}/versions/{version_id}",
            nothing.clone(),
        ),
        (
            "POST",
            "/media/{media_id}/versions/{version_id}/restore",
            nothing.clone(),
        ),
        ("DELETE", "/members/{user_id}", nothing.clone()),
        ("PATCH", "/members/{user_id}", json!({ "role_id": NOBODY })),
        ("DELETE", "/plans/{plan_id}", nothing.clone()),
        ("POST", "/roles", role.clone()),
        ("DELETE", "/roles/{role_id}", nothing.clone()),
        ("PATCH", "/roles/{role_id}", role),
        (
            "POST",
            "/types",
            json!({ "kind": "collection", "key": "article", "name": "Article" }),
        ),
        ("DELETE", "/types/{type_id}", nothing.clone()),
        ("PATCH", "/types/{type_id}", json!({ "name": "Article" })),
        ("POST", "/types/{type_id}/archive", nothing.clone()),
        (
            "DELETE",
            "/types/{type_id}/draft?revision=1",
            nothing.clone(),
        ),
        (
            "PUT",
            "/types/{type_id}/draft",
            json!({ "revision": 0, "based_on": 1, "fields": [] }),
        ),
        (
            "POST",
            "/types/{type_id}/draft/from/{number}",
            json!({ "revision": 0 }),
        ),
        ("POST", "/types/{type_id}/fields", field),
        (
            "POST",
            "/types/{type_id}/jobs/{job_id}/retry",
            nothing.clone(),
        ),
        (
            "POST",
            "/types/{type_id}/jobs/{job_id}/stop",
            nothing.clone(),
        ),
        ("POST", "/types/{type_id}/order", json!({ "fields": [] })),
        (
            "POST",
            "/types/{type_id}/publish",
            json!({ "revision": 1, "seen": "" }),
        ),
        ("POST", "/types/{type_id}/reopen", nothing.clone()),
        (
            "POST",
            "/webhook-messages/{message_id}/again",
            nothing.clone(),
        ),
        ("POST", "/webhooks", hook.clone()),
        ("DELETE", "/webhooks/{webhook_id}", nothing.clone()),
        ("PATCH", "/webhooks/{webhook_id}", hook),
        ("POST", "/webhooks/{webhook_id}/new-secret", nothing.clone()),
        ("POST", "/webhooks/{webhook_id}/test", nothing.clone()),
        (
            "POST",
            "/websites",
            json!({ "host": "www.example.com", "environment": "production" }),
        ),
        ("DELETE", "/websites/{website_id}", nothing.clone()),
        ("PATCH", "/websites/{website_id}", json!({ "name": "Shop" })),
        ("POST", "/websites/{website_id}/check", nothing.clone()),
        (
            "POST",
            "/websites/{website_id}/check-connection",
            nothing.clone(),
        ),
        ("POST", "/websites/{website_id}/new-record", nothing),
    ]
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn nothing_is_saved_after_archiving() {
    let test = Test::with(&[
        ("STORAGE_URL", "http://127.0.0.1:1"),
        ("STORAGE_KEY_ID", "marked-id"),
        ("STORAGE_SECRET_KEY", "marked-storage-secret"),
        ("MEDIA_URL", "https://media.example.com/files"),
        ("CLAMAV_ADDRESS", "127.0.0.1:1"),
    ])
    .await;
    let mut owner = test.set_up().await;
    owner.add_phone().await;
    let project = owner.project("Example site").await;

    // A new route that changes something has to join the list. The first four are about the state itself,
    // and the last one reads for seconds, so it holds nothing.
    let state = [
        "",
        "/archive",
        "/reopen",
        "/restore",
        "/types/{type_id}/draft/check",
    ];
    let mut known: Vec<_> = changes()
        .iter()
        .map(|(method, path, _)| format!("{method} {}", path.split('?').next().unwrap()))
        .collect();
    let mut all: Vec<_> = all_routes()
        .into_iter()
        .filter_map(|(method, path)| {
            let path = path.strip_prefix("/api/v1/projects/{project}")?;
            let own = state.contains(&path) && method != "PATCH";
            (method != "GET" && !own).then(|| format!("{method} {path}"))
        })
        .collect();
    known.sort();
    all.sort();
    assert_eq!(known, all);

    // Each request starts while the project is open. It is archived before the request can save.
    let archive = async |sql: &'static str, method: &'static str, path: &str, body: Value| {
        let mut change = test.database.begin().await.unwrap();
        sqlx::query(sql).execute(&mut *change).await.unwrap();
        let path = path
            .split('/')
            .map(|part| if part.starts_with('{') { NOBODY } else { part })
            .collect::<Vec<_>>()
            .join("/");
        let path = format!("/projects/{project}{path}");
        let mut browser = owner.clone();
        let request = tokio::spawn(async move { browser.write(method, &path, body).await });
        let blocked = test.until_blocked().await;
        change.commit().await.unwrap();
        (blocked, request.await.unwrap())
    };
    let open = "update projects set archived_at = null, archived_by = null, suspended_at = null, deleted_at = null, deleted_by = null, erase_at = null";
    let archived = "update projects set archived_at = now(), archived_by = gen_random_uuid()";
    for (method, path, body) in changes() {
        let (blocked, answer) = archive(archived, method, path, body).await;
        assert!(blocked, "{method} {path} did not wait: {answer:?}");
        assert_eq!(
            (answer.status.as_u16(), answer.code()),
            (409, "project_archived"),
            "{method} {path}"
        );
        test.as_owner(open).await;
    }

    let rename = || json!({ "name": "Renamed" });
    let suspended = "update projects set suspended_at = now()";
    let (_, answer) = archive(suspended, "PATCH", "", rename()).await;
    expect(&answer, 403, "project_suspended");
    test.as_owner(open).await;
    let deleted = "update projects set deleted_at = now(), deleted_by = gen_random_uuid(), erase_at = now() + interval '30 days'";
    let (_, answer) = archive(deleted, "PATCH", "", rename()).await;
    expect(&answer, 404, "not_found");
    test.as_owner(open).await;
    let renamed = "select count(*) from projects where name = 'Renamed'";
    assert_eq!(test.count(renamed).await, 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn nobody_joins_a_project_that_is_being_archived() {
    let (test, mut owner, project) = with_project().await;
    let mut person = test.member("new@example.com").await;
    assert_eq!(
        invite(&mut owner, &project, "new@example.com", "Editor")
            .await
            .status,
        201
    );
    let token = json!({ "token": test.token().await });
    let mut archive = test.database.begin().await.unwrap();
    sqlx::query("update projects set archived_at = now(), archived_by = gen_random_uuid()")
        .execute(&mut *archive)
        .await
        .unwrap();
    let accept = tokio::spawn(async move { person.post("/invitations/accept", token).await });
    assert!(test.until_blocked().await);
    archive.commit().await.unwrap();
    expect(&accept.await.unwrap(), 410, "link_invalid");
    assert_eq!(test.really("select count(*) from project_members").await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_closed_project_sends_no_letters() {
    let (test, mut owner, project) = with_project().await;
    let (_, name, value) = website(&mut owner, &project, "www.example.com").await;
    test.dns.texts(&name, &[&value]);
    create_key(&mut owner, &project, json!({ "lifetime": "90_days" })).await;
    test.send_mail().await;
    let verified =
        "select count(*) from websites where state = 'verified' and answer_checked_at is not null";
    assert_eq!(test.really(verified).await, 1);

    let close = format!("/installation/projects/{project}/suspend");
    assert_eq!(owner.post(&close, json!({})).await.status, 200);
    test.send_mail().await;
    let letters = test.letters().len();

    // The record goes away, a key is about to end, and the website should be visited.
    test.dns.texts(&name, &[]);
    for sql in [
        "update api_keys set ends_at = now() + interval '14 days'",
        "update websites set answer_checked_at = null",
        "update outbox_jobs set run_at = now() where done_at is null",
        "insert into outbox_jobs (id, kind, payload, mail)
         select gen_random_uuid(), 'check_answer', jsonb_build_object('project', project_id, 'website', id), false from websites",
    ] {
        test.as_owner(sql).await;
    }
    test.send_mail().await;
    let missing = "select count(*) from websites where missing_since is not null and answer_checked_at is null";
    assert_eq!(test.really(missing).await, 1, "checked, but not visited");
    assert_eq!(test.letters().len(), letters);

    // Open again, it hears of it.
    let open = format!("/installation/projects/{project}/open");
    assert_eq!(owner.post(&open, json!({})).await.status, 200);
    test.send_mail().await;
    let path = format!("/projects/{project}");
    let gone = owner
        .write("DELETE", &path, json!({ "name": "Example site" }))
        .await;
    assert_eq!(gone.status, 200, "{gone:?}");
    test.send_mail().await;
    let letters = test.letters().len();
    test.as_owner("update websites set missing_since = now() - interval '8 days'")
        .await;
    test.as_owner(
        "update outbox_jobs set run_at = now() where done_at is null and kind = 'check_website'",
    )
    .await;
    test.send_mail().await;
    let ended = "select count(*) from websites where state = 'ended'";
    assert_eq!(test.really(ended).await, 1, "the check goes on");
    assert_eq!(test.letters().len(), letters);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_list_shows_your_projects_and_nothing_of_others() {
    let (test, mut owner, project) = with_project().await;
    let secret = owner.project("Secret example").await;
    let gone = owner.project("Gone").await;
    let mut editor = join(&test, &mut owner, &project, "editor@example.com", "Editor").await;
    join(&test, &mut owner, &gone, "viewer@example.com", "Viewer").await;
    let delete = json!({ "name": "Gone" });
    let deleted = owner
        .write("DELETE", &format!("/projects/{gone}"), delete)
        .await;
    assert_eq!(deleted.status, 200, "{deleted:?}");

    let seen = |answer: &Answer| -> Vec<Value> {
        let rows = answer.body["projects"].as_array().unwrap();
        rows.iter()
            .map(|row| json!([row["slug"], row["role"], row["owner"], row["members"]]))
            .collect()
    };
    let list = editor.get("/projects").await;
    assert_eq!(seen(&list), [json!([project, "Editor", false, 2])]);
    assert_eq!(list.body["deleted"], json!([]));
    let list = owner.get("/projects?sort=name").await;
    assert_eq!(
        seen(&list),
        [
            json!([project, "Owner", true, 2]),
            json!([secret, "Owner", true, 1])
        ]
    );
    assert_eq!(list.body["deleted"][0]["slug"], gone.as_str());
    let mut viewer = test.browser();
    viewer.sign_in("viewer@example.com", PASSWORD).await;
    let list = viewer.get("/projects").await;
    assert_eq!(list.body["projects"], json!([]));
    assert_eq!(list.body["deleted"], json!([]), "only owners restore");

    let names = async |browser: &mut Browser, search: &str| {
        let answer = browser.get(&format!("/projects/names{search}")).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        let rows = answer.body["projects"].as_array().unwrap();
        let rows: Vec<_> = rows.iter().map(|row| row["slug"].clone()).collect();
        json!([rows, answer.body["more"]])
    };
    assert_eq!(names(&mut editor, "").await, json!([[project], false]));
    assert_eq!(
        names(&mut owner, "").await,
        json!([[project, secret], false])
    );
    assert_eq!(
        names(&mut owner, "?search=%20EXAMPLE%20S").await,
        json!([[project], false])
    );
    assert_eq!(
        names(&mut editor, "?search=secret").await,
        json!([[], false])
    );
    assert_eq!(names(&mut owner, "?search=%25").await, json!([[], false]));

    // Reading the facts opens a project only for that.
    let mut db = test.database.begin().await.unwrap();
    let facts =
        "select (project_facts(id, gen_random_uuid())).members from projects where slug = $1";
    let counted: i64 = sqlx::query_scalar(facts)
        .bind(&project)
        .fetch_one(&mut *db)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("select count(*) from project_members")
        .fetch_one(&mut *db)
        .await
        .unwrap();
    assert_eq!((counted, left), (2, 0));
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn ten_projects_a_day_and_no_more() {
    let (test, mut owner) = Test::with_owner().await;
    for number in 0..10 {
        owner.project(&format!("Site {number}")).await;
    }
    let eleventh = owner.post("/projects", json!({ "name": "Site 10" })).await;
    expect(&eleventh, 429, "too_many");
    assert_eq!(test.count("select count(*) from projects").await, 10);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn every_change_writes_one_event() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let mut seen = test.count("select count(*) from audit_events").await;
    // Returns the answer, after a look at the log. An empty word: nothing changed, so nothing is written.
    let mut change = async |method: &str, path: String, body: Value, word: &str| {
        let path = if path.starts_with("/installation") {
            path
        } else {
            format!("{base}{path}")
        };
        let answer = owner.write(method, &path, body).await;
        assert!(
            answer.status.is_success() || word.is_empty(),
            "{method} {path}: {answer:?}"
        );
        let now = test.count("select count(*) from audit_events").await;
        let expected = i64::from(!word.is_empty());
        assert_eq!(now - seen, expected, "{method} {path}");
        seen = now;
        if !word.is_empty() {
            let last = "select count(*) from (select action from audit_events order by id desc limit 1) last where action = $1";
            let right: i64 = sqlx::query_scalar(last)
                .bind(word)
                .fetch_one(&test.database)
                .await
                .unwrap();
            assert_eq!(right, 1, "{method} {path} wrote another word than {word}");
        }
        answer.body
    };
    let id = |body: &Value| body["id"].as_str().unwrap().to_owned();
    let none = || json!({});

    change(
        "PATCH",
        String::new(),
        json!({ "name": "New name" }),
        "project.renamed",
    )
    .await;
    change("PATCH", String::new(), json!({ "name": "" }), "").await;
    let text = json!({ "description": "For a small shop." });
    change("PATCH", String::new(), text, "project.described").await;
    change("PATCH", String::new(), none(), "").await;
    let defaults = json!({ "website": { "value": { "name": "Shop", "title_pattern": "{title}", "search_engines": true } } });
    change(
        "PATCH",
        "/settings".into(),
        defaults.clone(),
        "settings.website_changed",
    )
    .await;
    change("PATCH", "/settings".into(), defaults, "").await;
    change(
        "PATCH",
        "/settings".into(),
        json!({ "content": { "value": { "needs_review": false } } }),
        "settings.content_changed",
    )
    .await;
    let role =
        |name: &str| json!({ "name": name, "description": "", "permissions": ["content.read"] });
    let made = change("POST", "/roles".into(), role("Writer"), "role.created").await;
    change("POST", "/roles".into(), role("Writer"), "").await;
    let path = format!("/roles/{}", id(&made));
    change("PATCH", path.clone(), role("Author"), "role.changed").await;
    let new = json!({ "email": "new@example.com", "role_id": made["id"] });
    let sent = change("POST", "/invitations".into(), new, "member.invited").await;
    let sent = format!("/invitations/{}", id(&sent));
    change("DELETE", sent.clone(), none(), "invitation.cancelled").await;
    change("DELETE", sent, none(), "").await;
    change("DELETE", path, none(), "role.deleted").await;

    let all = change("POST", "/environments".into(), none(), "environment.added").await;
    let all = all["environments"].as_array().unwrap();
    let staging = all.iter().find(|one| one["kind"] == "staging").unwrap();
    let path = format!("/environments/{}", id(staging));
    change(
        "POST",
        format!("{path}/archive"),
        none(),
        "environment.archived",
    )
    .await;
    change("POST", format!("{path}/archive"), none(), "").await;
    change(
        "POST",
        format!("{path}/reopen"),
        none(),
        "environment.reopened",
    )
    .await;

    let site = json!({ "host": "www.example.com", "environment": "production" });
    let site = change("POST", "/websites".into(), site, "website.added").await;
    let path = format!("/websites/{}", id(&site));
    let shop = json!({ "name": "Shop", "main": true });
    change("PATCH", path.clone(), shop.clone(), "website.changed").await;
    change("PATCH", path.clone(), shop, "").await;
    for (to, word) in [
        ("production", ""),
        ("staging", "website.moved_production_to_staging"),
        ("development", "website.moved_staging_to_development"),
        ("production", "website.moved_development_to_production"),
        ("development", "website.moved_production_to_development"),
        ("staging", "website.moved_development_to_staging"),
        ("production", "website.moved_staging_to_production"),
    ] {
        let to = json!({ "environment": to });
        change("PATCH", path.clone(), to, word).await;
    }
    change("DELETE", path, none(), "website.removed").await;

    let key = json!({ "name": "Server", "kind": "secret", "environment": "production", "drafts": false, "lifetime": "180_days" });
    let key = change("POST", "/keys".into(), key, "key.created").await;
    let path = format!("/keys/{}", id(&key));
    let limits = json!({ "per_minute": 60, "networks": ["203.0.113.0/24"] });
    change("PATCH", path.clone(), limits, "key.limits_changed").await;
    let wrong = json!({ "per_minute": 0, "networks": [] });
    change("PATCH", path.clone(), wrong, "").await;
    let pass = json!({ "environment": "production" });
    change("POST", "/explorer/pass".into(), pass, "").await;
    let later = json!({ "old_key_works": "1_day" });
    change("POST", format!("{path}/replace"), later, "key.replaced").await;
    change("POST", format!("{path}/revoke"), none(), "key.revoked").await;

    let hook = json!({ "name": "Website", "url": "https://www.example.com/", "environment": "production", "events": ["entry.published"] });
    let made = change("POST", "/webhooks".into(), hook.clone(), "webhook.added").await;
    let path = format!("/webhooks/{}", id(&made["webhook"]));
    change("PATCH", path.clone(), hook, "webhook.changed").await;
    change(
        "POST",
        format!("{path}/new-secret"),
        none(),
        "webhook.secret_renewed",
    )
    .await;
    change("DELETE", path, none(), "webhook.deleted").await;

    let app = json!({ "name": "Translator", "permissions": ["content.read"] });
    let made = change("POST", "/apps".into(), app.clone(), "app.added").await;
    let path = format!("/apps/{}", id(&made["app"]));
    change("PATCH", path.clone(), app, "app.changed").await;
    change(
        "POST",
        format!("{path}/new-token"),
        none(),
        "app.token_renewed",
    )
    .await;
    change("DELETE", path, none(), "app.removed").await;

    change(
        "POST",
        "/languages".into(),
        json!({ "code": "de" }),
        "language.added",
    )
    .await;
    change("DELETE", "/languages/de".into(), none(), "language.removed").await;
    let of = json!({ "kind": "collection", "key": "article", "name": "Article" });
    let of = change("POST", "/types".into(), of, "type.created").await;
    let of = format!("/types/{}", id(&of));
    change(
        "PATCH",
        of.clone(),
        json!({ "name": "Articles" }),
        "type.changed",
    )
    .await;
    let text = json!({ "name": "Headline", "shape": { "kind": "text" } });
    let mut field = text.clone();
    field["key"] = json!("headline");
    let made = change("POST", format!("{of}/fields"), field, "field.added").await;
    let path = format!("/fields/{}", id(&made["fields"][0]));
    change("PATCH", path.clone(), text, "field.changed").await;
    change("POST", format!("{path}/retire"), none(), "field.retired").await;
    change("POST", format!("{path}/restore"), none(), "field.restored").await;

    let entry = json!({ "type": "article", "document": { "headline": "First" } });
    let entry = change("POST", "/entries".into(), entry, "entry.created").await;
    let path = format!("/entries/{}", id(&entry));
    // It only starts here, because the worker is not running.
    let places = change("GET", "/environments".into(), none(), "").await;
    let release = format!(
        "/environments/{}/promotions",
        id(&places["environments"][0])
    );
    let mut chosen = json!({ "from": "development", "types": [id(&made)] });
    let path_to_check = format!("{release}/check");
    let summary = change("POST", path_to_check, chosen.clone(), "").await;
    chosen["seen"] = summary["seen"].clone();
    chosen["id"] = json!(uuid::Uuid::now_v7());
    change("POST", release.clone(), chosen.clone(), "release.started").await;
    change("POST", release, chosen, "").await;

    let place = json!({ "environment": "development", "language": "en" });
    let mut version = place.clone();
    version["number"] = json!(1);
    change(
        "POST",
        format!("{path}/publish"),
        version,
        "entry.published",
    )
    .await;
    change("DELETE", path.clone(), none(), "").await;
    change(
        "POST",
        format!("{path}/unpublish"),
        place,
        "entry.unpublished",
    )
    .await;
    change("DELETE", path.clone(), none(), "entry.deleted").await;
    change("POST", format!("{path}/restore"), none(), "entry.restored").await;

    change("POST", "/archive".into(), none(), "project.archived").await;
    change("POST", "/archive".into(), none(), "").await;
    change("POST", "/reopen".into(), none(), "project.reopened").await;
    let server = format!("/installation/projects/{project}");
    change(
        "POST",
        format!("{server}/suspend"),
        none(),
        "project.suspended",
    )
    .await;
    change("POST", format!("{server}/open"), none(), "project.opened").await;
    change(
        "DELETE",
        String::new(),
        json!({ "name": "New name" }),
        "project.deleted",
    )
    .await;
    change("POST", "/restore".into(), none(), "project.restored").await;
}

fn slugs(answer: &Answer) -> Vec<&str> {
    assert_eq!(answer.status, 200, "{answer:?}");
    let rows = answer.body["projects"].as_array().unwrap();
    rows.iter()
        .map(|row| row["slug"].as_str().unwrap())
        .collect()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn search_shows_only_own_projects() {
    let (test, mut owner, shop) = with_project().await;
    let blog = owner.project("Example blog").await;
    let secret = owner.project("Example secret").await;
    let mut viewer = join(&test, &mut owner, &shop, "viewer@example.com", "Viewer").await;

    assert_eq!(slugs(&viewer.get("/projects").await), [&shop]);
    assert_eq!(
        slugs(&viewer.get("/projects?search=EXAMPLE").await),
        [&shop]
    );
    let foreign = viewer.get("/projects?search=secret").await;
    assert_eq!(slugs(&foreign), [""; 0]);
    assert!(!foreign.text.contains(&secret), "{foreign:?}");
    // A place in somebody else's list says nothing about it either.
    let guess = format!("/projects?sort=name&after={secret}.Example+secret");
    assert_eq!(slugs(&viewer.get(&guess).await), [&shop]);

    // The signs of a pattern are only signs.
    assert_eq!(slugs(&owner.get("/projects?search=%25").await), [""; 0]);
    assert_eq!(slugs(&owner.get("/projects?search=blo_").await), [""; 0]);
    let by_name = owner.get("/projects?sort=name").await;
    assert_eq!(slugs(&by_name), [&blog, &secret, &shop]);
    let newest = owner.get("/projects?sort=created").await;
    assert_eq!(slugs(&newest), [&secret, &blog, &shop]);

    // The last event decides, and the website shows only where the role includes it.
    let site = json!({ "host": "www.example.com", "environment": "production" });
    let site = owner
        .post(&format!("/projects/{shop}/websites"), site)
        .await;
    assert_eq!(site.status, 201, "{site:?}");
    let active = owner.get("/projects").await;
    assert_eq!(slugs(&active), [&shop, &secret, &blog]);
    let first = &active.body["projects"][0];
    assert_eq!(first["website"], "www.example.com");
    assert_eq!(first["environment"], "development");
    let seen = viewer.get("/projects").await;
    assert_eq!(seen.body["projects"][0]["website"], Value::Null);
    assert!(!seen.text.contains("www.example.com"));
    create_key(&mut owner, &shop, json!({})).await;
    let row = owner.get("/projects?search=site").await.body["projects"][0].clone();
    assert_eq!(row["environment"], "production");

    owner
        .post(&format!("/projects/{blog}/archive"), json!({}))
        .await;
    assert_eq!(slugs(&owner.get("/projects?state=archived").await), [&blog]);
    let open = owner.get("/projects?state=active&sort=name").await;
    assert_eq!(slugs(&open), [&secret, &shop]);
    assert_eq!(
        slugs(&owner.get("/projects?state=suspended").await),
        [""; 0]
    );

    owner
        .write(
            "DELETE",
            &format!("/projects/{secret}"),
            json!({ "name": "Example secret" }),
        )
        .await;
    let all = owner.get("/projects").await;
    assert_eq!(all.body["deleted"][0]["slug"], secret.as_str());
    let found = owner.get("/projects?search=example").await;
    assert_eq!(slugs(&found), [&blog, &shop]);
    assert_eq!(found.body["deleted"], json!([]));

    for wrong in [
        "state=closed",
        "sort=members",
        "sort=name&after=no-place",
        "after=example.yesterday",
        "after=example.99999999999999999999",
        "after=example.9223372036854775807",
        "sort=name&after=example.%00",
        "role=owner",
    ] {
        let answer = owner.get(&format!("/projects?{wrong}")).await;
        expect(&answer, 400, "bad_request");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn paging_survives_equal_values() {
    let (test, mut owner) = Test::with_owner().await;
    // Same name, same moment. Only the page address tells them apart.
    test.as_owner(
        "with made as (insert into projects (id, slug, name, created_at)
                       select gen_random_uuid(), 'same-' || n, 'Same. Name', '2026-01-01' from generate_series(1, 120) n returning id),
              roles as (insert into roles (project_id, id, name, owner) select id, id, 'Owner', true from made returning project_id)
         insert into project_members (project_id, user_id, role_id) select project_id, (select id from users limit 1), project_id from roles",
    )
    .await;
    for sort in ["name", "created", "last_activity"] {
        let mut seen = Vec::new();
        let mut after = String::new();
        let mut pages = 0;
        loop {
            let answer = owner.get(&format!("/projects?sort={sort}{after}")).await;
            seen.extend(slugs(&answer).into_iter().map(str::to_owned));
            pages += 1;
            // Leaving the last project of a page does not end the list.
            let last = seen.last().unwrap().clone();
            sqlx::query("update projects set name = 'Away', created_at = '2020-01-01', deleted_at = now(), deleted_by = id, erase_at = now() + interval '30 days' where slug = $1")
                .bind(&last)
                .execute(&mut <sqlx::PgConnection as sqlx::Connection>::connect(&test.owner_url).await.unwrap())
                .await
                .unwrap();
            let Some(next) = answer.body["next"].as_str() else {
                break;
            };
            let next: String = url::form_urlencoded::byte_serialize(next.as_bytes()).collect();
            after = format!("&after={next}");
        }
        let all = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!((all, seen.len(), pages), (120, 120, 3), "{sort}");
        test.as_owner("update projects set name = 'Same. Name', created_at = '2026-01-01', deleted_at = null, deleted_by = null, erase_at = null").await;
    }
    let server = owner.get("/installation/projects").await;
    assert_eq!(server.body["projects"].as_array().unwrap().len(), 50);
    assert!(server.body["next"].is_string());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn settings_refuse_unknown_fields() {
    let (test, mut owner, project) = with_project().await;
    let mut viewer = join(&test, &mut owner, &project, "viewer@example.com", "Viewer").await;
    let path = format!("/projects/{project}/settings");
    let first = owner.get(&path).await;
    assert_eq!(
        first.body,
        json!({
            "website": { "value": { "name": "", "title_pattern": "{title}", "descriptions": {}, "share_picture": null, "search_engines": true }, "changed_at": null },
            "content": { "value": { "needs_review": false }, "changed_at": null },
        })
    );
    let right = json!({ "name": "Shop", "title_pattern": "{title} | Shop", "descriptions": { "en": " News. " }, "search_engines": false });
    let change =
        |value: &Value, at: &Value| json!({ "website": { "value": value, "changed_at": at } });

    for (place, field) in [
        ("", "secret"),
        ("/website", "project"),
        ("/website/value", "api_key"),
    ] {
        let mut wrong = change(&right, &Value::Null);
        wrong.pointer_mut(place).unwrap()[field] = json!("x");
        let answer = owner.write("PATCH", &path, wrong).await;
        expect(&answer, 422, "invalid_fields");
    }
    for (field, value, problem) in [
        ("name", json!(" "), "required"),
        ("name", json!("a\u{202E}b"), "invalid_name"),
        ("title_pattern", json!("Shop"), "title_missing"),
        ("title_pattern", json!("{title} {name}"), "title_missing"),
        ("descriptions", json!({ "de": "Hallo" }), "unknown_language"),
        ("descriptions", json!({ "en": "a".repeat(161) }), "too_long"),
        ("share_picture", json!(NOBODY), "not_a_picture"),
    ] {
        let mut wrong = right.clone();
        wrong[field] = value;
        let answer = owner
            .write("PATCH", &path, change(&wrong, &Value::Null))
            .await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"][field], problem);
    }
    assert_eq!(owner.get(&path).await.body, first.body, "nothing was saved");

    let saved = owner
        .write("PATCH", &path, change(&right, &Value::Null))
        .await;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(
        saved.body["website"]["value"]["descriptions"]["en"],
        "News."
    );
    let at = saved.body["website"]["changed_at"].clone();
    // Whoever still has the page from before gets told, and changes nothing.
    let late = owner
        .write("PATCH", &path, change(&right, &Value::Null))
        .await;
    expect(&late, 409, "changed_meanwhile");
    let (mut one, mut two) = (owner.clone(), owner.clone());
    let (one, two) = tokio::join!(
        one.write("PATCH", &path, change(&right, &at)),
        two.write("PATCH", &path, change(&right, &at)),
    );
    let mut both = [one.status.as_u16(), two.status.as_u16()];
    both.sort_unstable();
    assert_eq!(both, [200, 409]);

    // Everyone in the project may read them, and only some may change them.
    assert_eq!(viewer.get(&path).await.status, 200);
    let answer = viewer.write("PATCH", &path, json!({})).await;
    expect(&answer, 403, "permission_denied");
    let answer = viewer
        .write(
            "PATCH",
            &format!("/projects/{project}"),
            json!({ "description": "Mine" }),
        )
        .await;
    expect(&answer, 403, "permission_denied");

    // New types start with what the project asks for, components never do.
    let review = json!({ "content": { "value": { "needs_review": true } } });
    assert_eq!(owner.write("PATCH", &path, review).await.status, 200);
    for (kind, key, needed) in [
        ("collection", "article", true),
        ("component", "quote", false),
    ] {
        let of = json!({ "kind": kind, "key": key, "name": key });
        let of = owner.post(&format!("/projects/{project}/types"), of).await;
        assert_eq!(of.body["needs_review"], needed, "{of:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_project_is_made_whole_or_not_at_all() {
    let (test, mut owner) = Test::with_owner().await;
    let right = json!({
        "name": "Shop", "description": " News of a small shop. ", "website": "www.example.com",
        "staging": true, "preview_origin": "http://localhost:4000/",
    });
    for (field, value, problem) in [
        ("description", json!("a".repeat(161)), "too_long"),
        (
            "preview_origin",
            json!("https://www.example.com"),
            "not_localhost",
        ),
        (
            "preview_origin",
            json!("http://localhost.evil.example"),
            "not_localhost",
        ),
        (
            "preview_origin",
            json!("http://127.0.0.1:4000"),
            "not_localhost",
        ),
        (
            "preview_origin",
            json!("javascript:alert(1)"),
            "not_localhost",
        ),
        ("website", json!("https://www.example.com"), "full_address"),
    ] {
        let mut wrong = right.clone();
        wrong[field] = value;
        let answer = owner.post("/projects", wrong).await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"][field], problem);
    }
    assert_eq!(test.count("select count(*) from projects").await, 0);

    let made = owner.post("/projects", right).await;
    assert_eq!(made.status, 201, "{made:?}");
    assert_eq!(made.body["description"], "News of a small shop.");
    let base = format!("/projects/{}", made.body["slug"].as_str().unwrap());
    let environments = owner.get(&format!("{base}/environments")).await;
    let all: Vec<_> = environments.body["environments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| json!([one["kind"], one["preview_origin"], one["websites"]]))
        .collect();
    assert_eq!(
        all,
        [
            json!(["production", null, 1]),
            json!(["staging", null, 0]),
            json!(["development", "http://localhost:4000", 0]),
        ]
    );
    let plain = owner.project("Plain").await;
    let environments = owner.get(&format!("/projects/{plain}/environments")).await;
    assert_eq!(
        environments.body["environments"].as_array().unwrap().len(),
        2
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_overview_shows_each_part_only_to_those_who_may_see_it() {
    let (test, mut owner, project) = with_project().await;
    let path = format!("/projects/{project}/overview");
    let mut viewer = join(&test, &mut owner, &project, "viewer@example.com", "Viewer").await;
    let site = json!({ "host": "www.example.com", "environment": "production" });
    owner
        .post(&format!("/projects/{project}/websites"), site)
        .await;
    create_key(
        &mut owner,
        &project,
        json!({ "environment": "development" }),
    )
    .await;

    let all = owner.get(&path).await.body;
    assert_eq!(all["environments"], json!(["production", "development"]));
    assert_eq!(all["websites"]["main"]["host"], "www.example.com");
    assert_eq!(
        (&all["keys"]["total"], &all["keys"]["for_production"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(all["content"]["published_at"], Value::Null);
    assert_eq!(all["recent"].as_array().unwrap().len(), 5);
    assert_eq!(all["recent"][0]["action"], "key.created");

    let seen = viewer.get(&path).await.body;
    let parts: Vec<_> = seen
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(parts, ["content", "environments"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn members_see_the_day_and_not_the_time() {
    let (test, mut owner, project) = with_project().await;
    let mut editor = join(&test, &mut owner, &project, "editor@example.com", "Editor").await;
    let members = format!("/projects/{project}/members");
    let days = async |owner: &mut Browser| -> Vec<Value> {
        let answer = owner.get(&members).await;
        let rows = answer.body["members"].as_array().unwrap();
        rows.iter().map(|row| row["seen_on"].clone()).collect()
    };
    let today = json!(time::OffsetDateTime::now_utc().date().to_string());
    // Joining is not opening, and neither is the list of projects.
    editor.get("/projects").await;
    assert_eq!(days(&mut owner).await, [today.clone(), Value::Null]);
    editor.get(&format!("/projects/{project}")).await;
    assert_eq!(days(&mut owner).await, [today.clone(), today.clone()]);

    // Written once a day, not with every request.
    let writes = "select xmin::text::bigint from project_members where seen_on is not null order by joined_at desc limit 1";
    let before = test.really(writes).await;
    editor.get(&format!("/projects/{project}")).await;
    assert_eq!(test.really(writes).await, before);
    test.as_owner("update project_members set seen_on = '2026-01-02'")
        .await;
    editor.get(&format!("/projects/{project}/overview")).await;
    assert_eq!(days(&mut owner).await[1], today);
    // The other project does not learn of it.
    let other = owner.project("Other").await;
    let rows = owner.get(&format!("/projects/{other}/members")).await;
    assert_eq!(rows.body["members"].as_array().unwrap().len(), 1);
}

/// Makes a role of its own for one more person.
async fn person_who_may(
    test: &Test,
    owner: &mut Browser,
    project: &str,
    name: &str,
    permissions: &[&str],
) -> Browser {
    let role = json!({ "name": name, "description": "", "permissions": permissions });
    let made = owner
        .post(&format!("/projects/{project}/roles"), role)
        .await;
    assert_eq!(made.status, 201, "{made:?}");
    let email = format!("{}@example.com", name.to_lowercase());
    join(test, owner, project, &email, name).await
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_moved_website_reads_only_its_new_environment() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let (id, name, value) = website(&mut owner, &project, "www.example.com").await;
    test.dns.texts(&name, &[&value]);
    test.send_mail().await;
    let mut keys = Vec::new();
    for environment in ["production", "development"] {
        let change = json!({ "kind": "public", "environment": environment });
        let key = create_key(&mut owner, &project, change).await;
        keys.push(key.body["key"].as_str().unwrap().to_owned());
    }
    let site = Some("https://www.example.com");
    assert_eq!(read_key(&mut owner, &keys[0], site).await.status, 200);
    let closed = read_key(&mut owner, &keys[1], site).await;
    expect(&closed, 403, "origin_not_allowed");
    let environments = owner.get(&format!("{base}/environments")).await;
    let production = environments.body["environments"][0]["id"].as_str().unwrap();
    let production = format!("{base}/environments/{production}");
    let preview = json!({ "preview_origin": "https://www.example.com" });
    let preview = owner.write("PATCH", &production, preview).await;
    assert_eq!(preview.body["environments"][0]["preview_works"], true);
    assert_eq!(places(&mut owner, &project).await[0]["preview_works"], true);

    let path = format!("{base}/websites/{id}");
    let to = |environment: &str| json!({ "environment": environment });
    let moved = owner.write("PATCH", &path, to("development")).await;
    assert_eq!(moved.status, 200, "{moved:?}");
    // Both keys change sides with the next request, and the proof is the old one.
    let closed = read_key(&mut owner, &keys[0], site).await;
    expect(&closed, 403, "origin_not_allowed");
    let open = read_key(&mut owner, &keys[1], site).await;
    assert_eq!(open.body["environment"], "development", "{open:?}");
    assert_eq!(
        json!([
            moved.body["environment"],
            moved.body["state"],
            moved.body["record_value"]
        ]),
        json!(["development", "verified", value])
    );
    // Production has a website for previews that is no longer its own.
    let old = owner.get(&production).await;
    assert_eq!(
        json!([
            old.body["kind"],
            old.body["preview_works"],
            old.body["websites"]
        ]),
        json!(["production", false, 0])
    );
    assert_eq!(
        places(&mut owner, &project).await[0]["preview_works"],
        false
    );

    // Websites alone are not enough when production is on one side.
    let rights = ["websites.read", "websites.manage", "keys.manage"];
    let mut helper = person_who_may(&test, &mut owner, &project, "Helper", &rights).await;
    let refused = helper.write("PATCH", &path, to("production")).await;
    expect(&refused, 403, "permission_denied");
    let staging = owner.post(&format!("{base}/environments"), json!({})).await;
    assert_eq!(staging.status, 201);
    let staging = staging.body["environments"][1]["id"].as_str().unwrap();
    let staging = format!("{base}/environments/{staging}");
    let moved = helper.write("PATCH", &path, to("staging")).await;
    assert_eq!(moved.body["environment"], "staging", "{moved:?}");
    let moved = owner.write("PATCH", &path, to("production")).await;
    assert_eq!(moved.status, 200, "{moved:?}");
    let refused = helper.write("PATCH", &path, to("staging")).await;
    expect(&refused, 403, "permission_denied");

    let archive = owner.post(&format!("{staging}/archive"), json!({})).await;
    assert_eq!(archive.status, 200);
    let refused = owner.write("PATCH", &path, to("staging")).await;
    expect(&refused, 409, "environment_archived");

    // A session left open can rename it, and cannot move it.
    test.as_owner("update sessions set checked_at = now() - interval '11 minutes'")
        .await;
    let refused = owner.write("PATCH", &path, to("development")).await;
    expect(&refused, 403, "step_up_required");
    let name = json!({ "name": " Shop ", "environment": "production" });
    let named = owner.write("PATCH", &path, name).await;
    assert_eq!(
        json!([named.body["name"], named.body["environment"]]),
        json!(["Shop", "production"])
    );
    let long = json!({ "name": "a".repeat(81) });
    let refused = owner.write("PATCH", &path, long).await;
    assert_eq!(refused.body["error"]["fields"]["name"], "too_long");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_project_has_one_main_website() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}/websites");
    let mut ids = Vec::new();
    for host in ["one.example.com", "two.example.com"] {
        ids.push(website(&mut owner, &project, host).await.0);
    }
    let shown = async |owner: &mut Browser| {
        let list = owner.get("/projects").await;
        let one = owner.get(&format!("/projects/{project}/overview")).await;
        let host = list.body["projects"][0]["website"].clone();
        assert_eq!(one.body["websites"]["main"]["host"], host);
        host
    };
    // Without a main one, the first.
    assert_eq!(shown(&mut owner).await, "one.example.com");
    let main = |main: bool| json!({ "main": main });
    for (id, host) in ids.iter().zip(["one.example.com", "two.example.com"]) {
        let set = owner
            .write("PATCH", &format!("{base}/{id}"), main(true))
            .await;
        assert_eq!(set.body["main"], true, "{set:?}");
        assert_eq!(shown(&mut owner).await, host);
    }
    let first = owner.get(&format!("{base}/{}", ids[0])).await;
    assert_eq!(first.body["main"], false);

    // Both at the same moment: one after the other, and the last one stays.
    for _ in 0..5 {
        let mut tries = Vec::new();
        for id in &ids {
            let (mut browser, path) = (owner.clone(), format!("{base}/{id}"));
            let body = main(true);
            tries.push(tokio::spawn(async move {
                browser.write("PATCH", &path, body).await
            }));
        }
        for one in tries {
            assert_eq!(one.await.unwrap().status, 200);
        }
        let mains = "select count(*) from websites where main";
        assert_eq!(test.really(mains).await, 1);
    }
    let last = if shown(&mut owner).await == "one.example.com" {
        0
    } else {
        1
    };
    let path = format!("{base}/{}", ids[last]);
    let gone = owner.write("PATCH", &path, main(false)).await;
    assert_eq!(gone.body["main"], false, "{gone:?}");
    assert_eq!(shown(&mut owner).await, "one.example.com");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn keys_of_production_need_their_own_right() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}/keys");
    let key = |environment: &str| json!({ "name": "Server", "kind": "secret", "environment": environment, "drafts": false, "lifetime": "180_days" });
    let live = create_key(&mut owner, &project, json!({})).await;
    let live = format!("{base}/{}", live.body["id"].as_str().unwrap());
    let again = || json!({ "old_key_works": "1_day" });
    let limits = || json!({ "per_minute": 60, "networks": [] });

    let rights = ["keys.read", "keys.manage"];
    let mut builder = person_who_may(&test, &mut owner, &project, "Builder", &rights).await;
    let refused = builder.post(&base, key("production")).await;
    expect(&refused, 403, "permission_denied");
    let refused = builder.post(&format!("{live}/replace"), again()).await;
    expect(&refused, 403, "permission_denied");
    let refused = builder.post(&format!("{live}/revoke"), json!({})).await;
    expect(&refused, 403, "permission_denied");
    let refused = builder.write("PATCH", &live, limits()).await;
    expect(&refused, 403, "permission_denied");
    let made = builder.post(&base, key("development")).await;
    assert_eq!(made.status, 201, "{made:?}");
    let own = format!("{base}/{}", made.body["id"].as_str().unwrap());
    let changed = builder.write("PATCH", &own, limits()).await;
    assert_eq!(changed.status, 200, "{changed:?}");
    let replaced = builder.post(&format!("{own}/replace"), again()).await;
    assert_eq!(replaced.status, 201, "{replaced:?}");
    let revoked = builder.post(&format!("{own}/revoke"), json!({})).await;
    assert_eq!(revoked.status, 204, "{revoked:?}");

    // The second right alone is nothing.
    let rights = ["keys.read", "keys.manage_production"];
    let mut half = person_who_may(&test, &mut owner, &project, "Half", &rights).await;
    for environment in ["production", "development"] {
        let refused = half.post(&base, key(environment)).await;
        expect(&refused, 403, "permission_denied");
    }
    let refused = half.post(&format!("{live}/revoke"), json!({})).await;
    expect(&refused, 403, "permission_denied");
    assert_eq!(owner.get(&live).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn numbers_of_content_need_the_right_to_read_it() {
    let (test, mut owner, project) = with_project().await;
    let path = format!("/projects/{project}/environments");
    let mut guest = person_who_may(&test, &mut owner, &project, "Guest", &[]).await;
    for (who, sees) in [(&mut owner, true), (&mut guest, false)] {
        let all = who.get(&path).await;
        assert_eq!(all.status, 200, "{all:?}");
        let id = all.body["environments"][0]["id"].as_str().unwrap();
        let one = who.get(&format!("{path}/{id}")).await;
        assert_eq!(one.body, all.body["environments"][0]);
        assert_eq!(one.body.get("published").is_some(), sees, "{one:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn old_roles_keep_what_they_could() {
    use sqlx::Connection;
    let (name, owner_url) = Test::before(14).await;
    let mut owner = sqlx::PgConnection::connect(&owner_url).await.unwrap();
    // As the version before left it: a role of each kind, and three apps.
    let old = "
        do $$ declare name text; begin
            foreach name in array array['roles', 'role_permissions', 'environments', 'apps'] loop
                execute format('alter table %I no force row level security', name);
            end loop;
        end $$;
        insert into projects (id, slug, name) values ('00000000-0000-0000-0000-000000000001', 'old', 'Old');
        insert into environments (project_id, id, kind)
            select '00000000-0000-0000-0000-000000000001', gen_random_uuid(), kind from unnest(array['production', 'development', 'staging']) kind;
        insert into roles (project_id, id, name, owner) values
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'Owner', true),
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'Publisher', false),
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'Builder', false),
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'Reader', false);
        insert into role_permissions (project_id, role_id, permission)
            select project_id, id, word from roles join (values ('Publisher', 'content.publish'), ('Publisher', 'content.read'),
                ('Builder', 'keys.manage'), ('Reader', 'content.read')) as given (role, word) on given.role = name;
        insert into apps (project_id, id, name, permissions, finder, token_hash, removed_at)
            select '00000000-0000-0000-0000-000000000001', gen_random_uuid(), name, permissions, finder, decode(repeat('00', 32), 'hex'), removed
            from (values ('Import', array['content.publish'], 'aaaaaaaa', null::timestamptz), ('Search', array['content.read'], 'bbbbbbbb', null),
                         ('Gone', array['content.publish'], 'cccccccc', now())) as app (name, permissions, finder, removed);
        do $$ declare name text; begin
            foreach name in array array['roles', 'role_permissions', 'environments', 'apps'] loop
                execute format('alter table %I force row level security', name);
            end loop;
        end $$;";
    sqlx::raw_sql(old).execute(&mut owner).await.unwrap();
    rushwork::database::migrate(&owner_url.clone().into())
        .await
        .unwrap();

    let test = Test::on(name, owner_url, &[]).await;
    use sqlx::Row;
    let rows = test
        .as_owner("select r.name || ' ' || p.permission from role_permissions p join roles r on r.id = p.role_id order by 1")
        .await;
    let words: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
    assert_eq!(
        words,
        [
            "Builder keys.manage",
            "Builder keys.manage_production",
            "Publisher content.publish",
            "Publisher content.publish_production",
            "Publisher content.read",
            "Reader content.read",
        ]
    );
    let rows = test
        .as_owner("select a.name || ' ' || e.kind from app_environments x join apps a on a.id = x.app_id join environments e on e.id = x.environment_id order by 1")
        .await;
    let places: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
    assert_eq!(
        places,
        ["Import development", "Import production", "Import staging"]
    );
    // The migration lifted row security for a moment. It has to be back.
    let open = "select count(*) from pg_class where relnamespace = 'public'::regnamespace and relrowsecurity and not relforcerowsecurity";
    assert_eq!(test.really(open).await, 0);
}

/// Changes both limits of a key, and gives back what the server says.
async fn limit_key(
    owner: &mut Browser,
    project: &str,
    key: &Answer,
    per_minute: i64,
    networks: Value,
) -> Answer {
    let path = format!(
        "/projects/{project}/keys/{}",
        key.body["id"].as_str().unwrap()
    );
    let body = json!({ "per_minute": per_minute, "networks": networks });
    owner.write("PATCH", &path, body).await
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_key_works_only_from_its_networks() {
    let (test, mut owner, project) = with_project().await;
    let (mut server, mut thief) = (test.browser(), test.browser());
    let change = json!({ "networks": [server.address], "per_minute": 3 });
    let key = create_key(&mut owner, &project, change).await;
    assert_eq!(key.body["networks"], json!([server.address]));
    let secret = key.body["key"].as_str().unwrap().to_owned();

    // The address is asked only after the whole key was right, so a wrong one learns nothing.
    let wrong = common::mistyped(&secret);
    let answer = read_key(&mut thief, &wrong, None).await;
    expect(&answer, 401, "key_invalid");
    // More often than the key may ask in a minute, and the server still gets its answers.
    for _ in 0..4 {
        let answer = read_key(&mut thief, &secret, None).await;
        expect(&answer, 403, "address_not_allowed");
    }
    // A page that carries the key learns nothing either.
    let answer = read_key(&mut thief, &secret, Some("https://evil.example")).await;
    expect(&answer, 403, "address_not_allowed");
    assert!(!answer.headers.contains_key("access-control-allow-origin"));
    let used = "select count(*) from api_keys where last_used_at is not null";
    assert_eq!(test.really(used).await, 0);
    assert_eq!(read_key(&mut server, &secret, None).await.status, 200);

    // One line in an hour, with the address of the thief.
    let told = "select count(*) from audit_events where action = 'key.address_refused'";
    assert_eq!(test.count(told).await, 1);
    let address: String = sqlx::query_scalar(
        "select host(address) from audit_events where action = 'key.address_refused' and actor_id is null",
    )
    .fetch_one(&test.database)
    .await
    .unwrap();
    assert_eq!(address, thief.address);

    // A change counts from the next request, in both directions.
    let moved = limit_key(&mut owner, &project, &key, 3, json!(["198.18.0.0/15"])).await;
    assert_eq!(
        moved.body["networks"],
        json!(["198.18.0.0/15"]),
        "{moved:?}"
    );
    assert_eq!(read_key(&mut thief, &secret, None).await.status, 200);
    let moved = limit_key(&mut owner, &project, &key, 3, json!(["2001:db8::/32"])).await;
    assert_eq!(moved.status, 200, "{moved:?}");
    let answer = read_key(&mut server, &secret, None).await;
    expect(&answer, 403, "address_not_allowed");
    let open = limit_key(&mut owner, &project, &key, 3, json!([])).await;
    assert_eq!(open.body["networks"], json!([]), "{open:?}");
    assert_eq!(read_key(&mut server, &secret, None).await.status, 200);

    // Trying on and on from the wrong place is stopped like guessing is.
    limit_key(&mut owner, &project, &key, 3, json!(["203.0.113.7"])).await;
    let mut stubborn = test.browser();
    for _ in 0..60 {
        let answer = read_key(&mut stubborn, &secret, None).await;
        expect(&answer, 403, "address_not_allowed");
    }
    let answer = read_key(&mut stubborn, &secret, None).await;
    expect(&answer, 429, "too_many");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_forged_address_does_not_help() {
    let (test, mut owner, project) = with_project().await;
    let change = json!({ "networks": ["203.0.113.0/24"] });
    let key = create_key(&mut owner, &project, change).await;
    let secret = key.body["key"].as_str().unwrap().to_owned();
    let with = async |browser: &mut Browser, headers: &[(&str, &str)]| {
        let mut request = Request::get("/delivery/v1/key")
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {secret}"));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        browser.send(request.body(Body::empty()).unwrap()).await
    };
    let forged = [
        ("x-forwarded-for", "203.0.113.7"),
        ("x-real-ip", "203.0.113.7"),
        ("x-client-ip", "203.0.113.7"),
        ("cf-connecting-ip", "203.0.113.7"),
        ("forwarded", "for=203.0.113.7"),
    ];
    let mut thief = test.browser();
    for header in forged {
        let answer = with(&mut thief, &[header]).await;
        expect(&answer, 403, "address_not_allowed");
    }
    let answer = with(&mut thief, &forged).await;
    expect(&answer, 403, "address_not_allowed");

    // Behind our own proxy, only what the proxy added at the end counts.
    let trusted = [("TRUSTED_PROXIES", "198.18.0.0/15".to_owned())];
    let mut proxy = Test::browser_for(test.restarted(&trusted).await);
    let real = with(&mut proxy, &[("x-forwarded-for", "203.0.113.7")]).await;
    assert_eq!(real.status, 200, "{real:?}");
    for wrong in ["203.0.113.7, 192.0.2.9", "192.0.2.9", "203.0.113.7, x"] {
        let answer = with(&mut proxy, &[("x-forwarded-for", wrong)]).await;
        expect(&answer, 403, "address_not_allowed");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn each_key_has_a_limit_of_its_own() {
    let (test, mut owner, project) = with_project().await;
    let small = create_key(&mut owner, &project, json!({ "per_minute": 2 })).await;
    let normal = create_key(&mut owner, &project, json!({})).await;
    assert_eq!(normal.body["per_minute"], 600);
    let text = |key: &Answer| key.body["key"].as_str().unwrap().to_owned();
    let mut server = test.browser();
    for _ in 0..2 {
        let answer = read_key(&mut server, &text(&small), None).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }
    let answer = read_key(&mut server, &text(&small), None).await;
    expect(&answer, 429, "too_many");
    let wait = answer.body["error"]["retry_after_seconds"].as_u64();
    assert!(wait.is_some_and(|wait| (1..=60).contains(&wait)));
    // Another address does not start anew, and another key does not wait.
    let answer = read_key(&mut test.browser(), &text(&small), None).await;
    expect(&answer, 429, "too_many");
    let answer = read_key(&mut server, &text(&normal), None).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    // More counts from the next request.
    let more = limit_key(&mut owner, &project, &small, 10, json!([])).await;
    assert_eq!(more.body["per_minute"], 10, "{more:?}");
    let answer = read_key(&mut server, &text(&small), None).await;
    assert_eq!(answer.status, 200, "{answer:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn limits_that_do_not_fit_are_refused() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}/keys");
    let secret = create_key(&mut owner, &project, json!({})).await;
    let public = create_key(&mut owner, &project, json!({ "kind": "public" })).await;
    let many: Vec<_> = (0..21).map(|last| format!("203.0.113.{last}")).collect();
    let one = json!(["203.0.113.7"]);
    for (key, per_minute, networks, field, problem) in [
        (&secret, 0, json!([]), "per_minute", "out_of_range"),
        (&secret, 6001, json!([]), "per_minute", "out_of_range"),
        (&secret, -1, json!([]), "per_minute", "out_of_range"),
        (&secret, 60, json!(many), "networks", "too_many"),
        (
            &secret,
            60,
            json!(["203.0.113.300"]),
            "networks",
            "invalid_network",
        ),
        (
            &secret,
            60,
            json!(["0.0.0.0/0"]),
            "networks",
            "every_address",
        ),
        (&public, 60, one.clone(), "networks", "only_secret"),
    ] {
        let answer = limit_key(&mut owner, &project, key, per_minute, networks.clone()).await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"], json!({ field: problem }));
        let kind = &key.body["kind"];
        let body = json!({ "name": "Server", "kind": kind, "environment": "production", "drafts": false, "lifetime": "180_days",
                           "per_minute": per_minute, "networks": networks });
        let answer = owner.post(&base, body).await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"], json!({ field: problem }));
    }
    // The database says no to the same, should a check ever be missing.
    use sqlx::Connection;
    let mut db = sqlx::PgConnection::connect(&test.owner_url).await.unwrap();
    for (statement, works) in [
        ("alter table api_keys no force row level security", true),
        (
            "update api_keys set networks = '{203.0.113.7}' where kind = 'secret'",
            true,
        ),
        (
            "update api_keys set networks = '{203.0.113.7}' where kind = 'public'",
            false,
        ),
        ("update api_keys set per_minute = 0", false),
        ("update api_keys set networks = '{}'", true),
        ("alter table api_keys force row level security", true),
    ] {
        let done = sqlx::query(statement).execute(&mut db).await;
        assert_eq!(done.is_ok(), works, "{statement}");
    }

    // A key without the new values gets the usual ones, and a replaced one keeps its own.
    assert_eq!(secret.body["per_minute"], 600);
    assert_eq!(secret.body["networks"], json!([]));
    let most = limit_key(&mut owner, &project, &secret, 6000, one.clone()).await;
    assert_eq!(most.status, 200, "{most:?}");
    let path = format!("{base}/{}", secret.body["id"].as_str().unwrap());
    let again = json!({ "old_key_works": "1_day" });
    let replaced = owner.post(&format!("{path}/replace"), again.clone()).await;
    assert_eq!(replaced.body["per_minute"], 6000, "{replaced:?}");
    assert_eq!(replaced.body["networks"], one);

    // An ended key is told from one that never was, and one of another project looks like the second.
    owner.post(&format!("{path}/revoke"), json!({})).await;
    let answer = limit_key(&mut owner, &project, &secret, 60, json!([])).await;
    expect(&answer, 409, "key_ended");
    let answer = owner.post(&format!("{path}/replace"), again).await;
    expect(&answer, 409, "key_ended");
    let other = owner.project("Other").await;
    for (project, key) in [(&other, &public), (&other, &secret)] {
        let answer = limit_key(&mut owner, project, key, 60, json!([])).await;
        expect(&answer, 404, "not_found");
    }

    test.as_owner("update sessions set checked_at = now() - interval '11 minutes'")
        .await;
    let answer = limit_key(&mut owner, &project, &public, 60, json!([])).await;
    expect(&answer, 403, "step_up_required");
    let changed = "select count(*) from audit_events where action = 'key.limits_changed'";
    assert_eq!(test.count(changed).await, 1);
}

async fn explorer_pass(person: &mut Browser, project: &str) -> Answer {
    let path = format!("/projects/{project}/explorer/pass");
    let body = json!({ "environment": "production" });
    person.post(&path, body).await
}

/// Each of these takes the right away again, and then the pass is worth nothing at once.
#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_pass_of_the_explorer_ends_with_the_right_to_read() {
    let (test, mut owner, project) = with_project().await;
    let base = format!("/projects/{project}");
    let mut reader = person_who_may(&test, &mut owner, &project, "Reader", &["content.read"]).await;
    let mut other = person_who_may(&test, &mut owner, &project, "Other", &[]).await;
    let refused = explorer_pass(&mut other, &project).await;
    expect(&refused, 403, "permission_denied");
    let mut stranger = test.member("stranger@example.com").await;
    let refused = explorer_pass(&mut stranger, &project).await;
    expect(&refused, 404, "not_found");

    let made = explorer_pass(&mut reader, &project).await;
    assert_eq!(made.status, 201, "{made:?}");
    let pass = made.body["pass"].as_str().unwrap().to_owned();
    // It needs no cookie, so the browser of the test is another one on purpose.
    let mut page = test.browser();
    let works = async |page: &mut Browser| read_key(page, &pass, None).await.status == 200;
    let answer = read_key(&mut page, &pass, None).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(
        answer.body,
        json!({ "project": "Example site", "environment": "production", "kind": "public", "drafts": false })
    );

    let person = reader.me().await;
    let role = async |owner: &mut Browser, name: &str| {
        let role = json!({ "role_id": owner.role(&project, name).await });
        let path = format!("{base}/members/{person}");
        assert_eq!(owner.write("PATCH", &path, role).await.status, 200);
    };
    role(&mut owner, "Other").await;
    expect(&read_key(&mut page, &pass, None).await, 401, "key_invalid");
    role(&mut owner, "Reader").await;
    assert!(works(&mut page).await);
    for (off, on) in [
        (
            "update users set status = 'suspended' where name = 'Your Name'",
            "update users set status = 'active' where name = 'Your Name'",
        ),
        (
            "update projects set archived_at = now(), archived_by = gen_random_uuid()",
            "update projects set archived_at = null, archived_by = null",
        ),
        (
            "update projects set suspended_at = now()",
            "update projects set suspended_at = null",
        ),
        (
            "update sessions set idle_ends_at = now()",
            "update sessions set idle_ends_at = ends_at",
        ),
    ] {
        test.as_owner(off).await;
        expect(&read_key(&mut page, &pass, None).await, 401, "key_invalid");
        test.as_owner(on).await;
        assert!(works(&mut page).await, "{on}");
    }
    // Only staging can be archived.
    let made = owner.post(&format!("{base}/environments"), json!({})).await;
    assert_eq!(made.status, 201, "{made:?}");
    let path = format!("{base}/explorer/pass");
    let made = reader
        .post(&path, json!({ "environment": "staging" }))
        .await;
    let staging = made.body["pass"].as_str().unwrap().to_owned();
    assert_eq!(read_key(&mut page, &staging, None).await.status, 200);
    test.as_owner("update environments set archived_at = now() where kind = 'staging'")
        .await;
    let answer = read_key(&mut page, &staging, None).await;
    expect(&answer, 401, "key_invalid");

    let answer = reader.post("/auth/logout", json!({})).await;
    assert!(answer.status.is_success(), "{answer:?}");
    expect(&read_key(&mut page, &pass, None).await, 401, "key_invalid");

    // Removed from the project, with a session that goes on.
    reader.sign_in("reader@example.com", PASSWORD).await;
    let made = explorer_pass(&mut reader, &project).await;
    let pass = made.body["pass"].as_str().unwrap().to_owned();
    assert_eq!(read_key(&mut page, &pass, None).await.status, 200);
    let path = format!("{base}/members/{person}");
    let gone = owner.write("DELETE", &path, json!({})).await;
    assert_eq!(gone.status, 204, "{gone:?}");
    expect(&read_key(&mut page, &pass, None).await, 401, "key_invalid");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_pass_of_the_explorer_works_only_from_the_studio() {
    let (test, mut owner, project) = with_project().await;
    // A verified website may read with a public key, but not with a pass.
    let (_, name, value) = website(&mut owner, &project, "www.example.com").await;
    test.dns.texts(&name, &[&value]);
    test.send_mail().await;
    let made = explorer_pass(&mut owner, &project).await;
    let pass = made.body["pass"].as_str().unwrap().to_owned();
    let mut page = test.browser();
    for (origin, site, works) in [
        (None, None, true),
        (None, Some("same-origin"), true),
        (Some(common::SITE), Some("same-origin"), true),
        (Some("https://www.example.com"), None, false),
        (Some("https://www.example.com"), Some("cross-site"), false),
        (Some("https://evil.example"), None, false),
        (Some("null"), None, false),
        (Some("https://cms.example.com:8443"), None, false),
        (Some("http://cms.example.com"), None, false),
        (None, Some("cross-site"), false),
        (None, Some("same-site"), false),
        (None, Some("none"), false),
    ] {
        let mut request = Request::get("/delivery/v1/key")
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {pass}"));
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        if let Some(site) = site {
            request = request.header("sec-fetch-site", site);
        }
        let answer = page.send(request.body(Body::empty()).unwrap()).await;
        if works {
            assert_eq!(answer.status, 200, "{origin:?} {site:?}");
        } else {
            expect(&answer, 403, "origin_not_allowed");
            assert!(!answer.headers.contains_key("access-control-allow-origin"));
        }
    }

    // It opens nothing but delivery, and never more than 60 times in a minute.
    let request = page
        .request("GET", &format!("/projects/{project}/entries"))
        .header(header::AUTHORIZATION, format!("Bearer {pass}"))
        .body(Body::empty())
        .unwrap();
    expect(&page.send(request).await, 401, "key_invalid");
    for wrong in [
        pass.replacen("rw_exp_", "rw_pre_", 1),
        pass.replacen("rw_exp_", "", 1),
        common::mistyped(&pass),
    ] {
        expect(&read_key(&mut page, &wrong, None).await, 401, "key_invalid");
    }
    for _ in 0..57 {
        assert_eq!(read_key(&mut page, &pass, None).await.status, 200);
    }
    expect(&read_key(&mut page, &pass, None).await, 429, "too_many");

    for _ in 0..29 {
        assert_eq!(explorer_pass(&mut owner, &project).await.status, 201);
    }
    expect(&explorer_pass(&mut owner, &project).await, 429, "too_many");
}
