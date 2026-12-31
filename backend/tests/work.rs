//! Reviews, plans, webhooks and apps, from the outside.

mod common;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU16, Ordering},
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, Request, StatusCode, header},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use common::{Answer, Browser, Test, all_routes};
use hmac::{Hmac, KeyInit, Mac};
use rushwork::modules::projects::permission::Permission;
use serde_json::{Value, json};
use sha2::Sha256;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::net::TcpListener;

fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

fn in_minutes(minutes: i64) -> String {
    (OffsetDateTime::now_utc() + Duration::minutes(minutes))
        .format(&Rfc3339)
        .unwrap()
}

/// The other side of a webhook.
#[derive(Clone)]
struct Receiver {
    seen: Arc<Mutex<Vec<(HeaderMap, String)>>>,
    status: Arc<AtomicU16>,
    url: String,
}

impl Receiver {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let receiver = Self {
            seen: Arc::default(),
            status: Arc::new(AtomicU16::new(204)),
            url: format!("http://{}/hook", listener.local_addr().unwrap()),
        };
        let routes = Router::new()
            .fallback(
                async |State(receiver): State<Self>, headers: HeaderMap, body: Bytes| {
                    let body = String::from_utf8(body.to_vec()).unwrap();
                    receiver.seen.lock().unwrap().push((headers, body));
                    let status =
                        StatusCode::from_u16(receiver.status.load(Ordering::Relaxed)).unwrap();
                    (status, [(header::LOCATION, "http://127.0.0.1:1/elsewhere")])
                },
            )
            .with_state(receiver.clone());
        tokio::spawn(async move { axum::serve(listener, routes).await });
        receiver
    }

    fn answers(&self, status: u16) {
        self.status.store(status, Ordering::Relaxed);
    }

    fn take(&self) -> Vec<(HeaderMap, Value)> {
        let seen = std::mem::take(&mut *self.seen.lock().unwrap());
        seen.into_iter()
            .map(|(headers, body)| (headers, serde_json::from_str(&body).unwrap()))
            .collect()
    }

    fn events(&self) -> Vec<String> {
        self.take()
            .iter()
            .map(|(_, body)| text(&body["type"]))
            .collect()
    }
}

struct Site {
    test: Test,
    owner: Browser,
    project: String,
    base: String,
    article: String,
}

impl Site {
    async fn new() -> Self {
        Self::with(&[("WEBHOOK_ALLOWED_NETWORKS", "127.0.0.0/8")]).await
    }

    async fn with(change: &[(&str, &str)]) -> Self {
        let test = Test::with(change).await;
        let mut owner = test.set_up().await;
        owner.add_phone().await;
        let project = owner.project("Example site").await;
        let base = format!("/projects/{project}");
        let mut site = Self {
            test,
            owner,
            project,
            base,
            article: String::new(),
        };
        let staging = json!({ "kind": "staging" });
        assert_eq!(site.post("/environments", staging).await.status, 201);
        let body = json!({ "kind": "collection", "key": "article", "name": "Article" });
        site.article = text(&site.post("/types", body).await.body["id"]);
        for (key, kind) in [("headline", "text"), ("address", "slug")] {
            let body = json!({ "key": key, "name": key, "shape": { "kind": kind }, "localized": true, "required": key == "headline" });
            let path = format!("/types/{}/fields", site.article);
            assert_eq!(site.post(&path, body).await.status, 201);
        }
        for environment in ["production", "staging"] {
            site.owner
                .release_types(&site.test, &site.base, environment)
                .await;
        }
        site
    }

    async fn post(&mut self, path: &str, body: Value) -> Answer {
        self.owner.post(&format!("{}{path}", self.base), body).await
    }

    async fn get(&mut self, path: &str) -> Answer {
        self.owner.get(&format!("{}{path}", self.base)).await
    }

    async fn write(&mut self, method: &str, path: &str, body: Value) -> Answer {
        let path = format!("{}{path}", self.base);
        self.owner.write(method, &path, body).await
    }

    async fn needs_review(&mut self) {
        let body = json!({ "name": "Article", "needs_review": true });
        let path = format!("/types/{}", self.article);
        let answer = self.write("PATCH", &path, body).await;
        assert_eq!(answer.body["needs_review"], true, "{answer:?}");
    }

    async fn article(&mut self, headline: &str) -> String {
        let body = json!({ "type": "article", "document": { "headline": headline, "address": headline.to_lowercase() } });
        let answer = self.post("/entries", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["id"])
    }

    async fn save(&mut self, entry: &str, number: i32, headline: &str) {
        let document = json!({ "headline": headline, "address": headline.to_lowercase() });
        let body = json!({ "language": "en", "number": number, "document": document });
        let answer = self.post(&format!("/entries/{entry}/document"), body).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    async fn publish(&mut self, entry: &str, environment: &str, number: i32) -> Answer {
        let body = json!({ "environment": environment, "language": "en", "number": number });
        self.post(&format!("/entries/{entry}/publish"), body).await
    }

    async fn plan(&mut self, entry: &str, action: &str, number: Option<i32>, at: &str) -> Answer {
        let body = json!({ "action": action, "environment": "production", "language": "en", "number": number, "at": at });
        self.post(&format!("/entries/{entry}/plans"), body).await
    }

    /// Moves every plan and every waiting job to this moment, and lets the worker run.
    async fn time_passes(&self) {
        self.test
            .as_owner("update planned_changes set run_at = now() - interval '1 second'")
            .await;
        self.test
            .as_owner("update outbox_jobs set run_at = now() - interval '1 second' where done_at is null and failed_at is null")
            .await;
        self.test.send_mail().await;
    }

    async fn join(&mut self, email: &str, role: &str) -> Browser {
        let mut person = self.test.member(email).await;
        let role = self.owner.role(&self.project, role).await;
        let body = json!({ "email": email, "role_id": role });
        assert_eq!(self.post("/invitations", body).await.status, 201);
        let token = json!({ "token": self.test.token().await });
        assert_eq!(person.post("/invitations/accept", token).await.status, 200);
        person
    }

    async fn hook(&mut self, receiver: &Receiver, environment: &str, events: &[&str]) -> Value {
        let body = json!({ "name": "Website", "url": receiver.url, "environment": environment, "events": events });
        let answer = self.post("/webhooks", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        answer.body
    }

    async fn app(&mut self, permissions: &[&str]) -> (String, String) {
        let body = json!({ "name": "Translator", "permissions": permissions });
        let answer = self.post("/apps", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        (text(&answer.body["app"]["id"]), text(&answer.body["token"]))
    }
}

/// As a program sends it: a token, no cookie, no CSRF token.
async fn call(browser: &Browser, token: &str, method: &str, path: &str, body: Value) -> Answer {
    let mut program = browser.clone();
    let request = Request::builder()
        .method(method)
        .uri(format!("/api/v1{path}"))
        .header(header::HOST, "cms.example.com")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    program.send(request).await
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn somebody_else_has_to_approve() {
    let mut site = Site::new().await;
    let mut editor = site.join("editor@example.com", "Editor").await;
    let mut viewer = site.join("viewer@example.com", "Viewer").await;
    let entry = site.article("First").await;
    site.needs_review().await;
    let review = format!("/entries/{entry}/review");
    let decision = format!("{}{review}/decision", site.base);

    expect(
        &site.publish(&entry, "production", 1).await,
        409,
        "review_needed",
    );
    // Trying it out needs nobody.
    assert_eq!(site.publish(&entry, "staging", 1).await.status, 200);

    let ask = json!({ "language": "en", "number": 1, "note": "Is the date right?" });
    expect(
        &viewer
            .post(&format!("{}{review}", site.base), ask.clone())
            .await,
        403,
        "permission_denied",
    );
    let asked = site.post(&review, ask).await;
    assert_eq!(asked.body["reviews"][0]["state"], "asked", "{asked:?}");
    assert_eq!(asked.body["reviews"][0]["note"], "Is the date right?");
    assert_eq!(asked.body["review_asked"], true);
    assert_eq!(asked.body["versions"][0]["yours"], true);
    let read = editor.get(&format!("{}/entries/{entry}", site.base)).await;
    assert_eq!(read.body["versions"][0]["yours"], false);
    let waiting = site.get("/entries?review_asked=true").await;
    assert_eq!(waiting.body["entries"].as_array().unwrap().len(), 1);

    let yes = json!({ "language": "en", "number": 1, "decision": "approved" });
    expect(
        &viewer.post(&decision, yes.clone()).await,
        403,
        "permission_denied",
    );
    // The owner wrote it. Owning the project does not help.
    expect(
        &site.post(&format!("{review}/decision"), yes.clone()).await,
        409,
        "own_version",
    );
    let no = json!({ "language": "en", "number": 1, "decision": "changes_wanted", "answer": "It is Tuesday." });
    let decided = editor.post(&decision, no).await;
    assert_eq!(decided.body["reviews"][0]["answer"], "It is Tuesday.");
    expect(
        &site.publish(&entry, "production", 1).await,
        409,
        "review_needed",
    );

    // A new version starts without a review, and the old one can no longer be approved.
    site.save(&entry, 1, "Second").await;
    expect(&editor.post(&decision, yes).await, 409, "changed_meanwhile");
    let read = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(read.body["reviews"], json!([]));
    let yes = json!({ "language": "en", "number": 2, "decision": "approved" });
    let approved = editor.post(&decision, yes).await;
    assert_eq!(approved.body["reviews"][0]["state"], "approved");
    assert_eq!(approved.body["review_asked"], false);
    assert_eq!(site.publish(&entry, "production", 2).await.status, 200);

    // Approving a version does not approve the next one.
    site.save(&entry, 2, "Third").await;
    expect(
        &site.publish(&entry, "production", 3).await,
        409,
        "review_needed",
    );
    let long = json!({ "language": "en", "number": 3, "note": "a".repeat(1001) });
    expect(&site.post(&review, long).await, 422, "invalid_fields");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_app_cannot_help_its_maker_to_approve_alone() {
    let mut site = Site::new().await;
    site.needs_review().await;
    let entry = site.article("First").await;
    let (_, token) = site.app(&["content.read", "content.update"]).await;
    let base = site.base.clone();
    let body = json!({ "language": "en", "number": 1, "document": { "headline": "Second", "address": "second" } });
    let path = format!("{base}/entries/{entry}/document");
    let saved = call(&site.owner, &token, "POST", &path, body).await;
    assert_eq!(saved.body["number"], 2, "{saved:?}");
    let yes = json!({ "language": "en", "number": 2, "decision": "approved" });
    let read = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(read.body["versions"][0]["yours"], true, "{read:?}");
    let path = format!("/entries/{entry}/review/decision");
    expect(&site.post(&path, yes.clone()).await, 409, "own_version");
    expect(
        &call(&site.owner, &token, "POST", &format!("{base}{path}"), yes).await,
        403,
        "permission_denied",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_plan_publishes_the_version_that_was_chosen() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    for (at, code) in [
        (in_minutes(-1), "in_the_past"),
        (in_minutes(60 * 24 * 400), "too_late"),
    ] {
        let answer = site.plan(&entry, "publish", Some(1), &at).await;
        assert_eq!(answer.body["error"]["fields"]["at"], code, "{answer:?}");
    }
    let answer = site.plan(&entry, "publish", None, &in_minutes(5)).await;
    assert_eq!(answer.body["error"]["fields"]["number"], "required");
    expect(
        &site.plan(&entry, "publish", Some(2), &in_minutes(5)).await,
        409,
        "changed_meanwhile",
    );

    let planned = site.plan(&entry, "publish", Some(1), &in_minutes(5)).await;
    assert_eq!(planned.status, 201, "{planned:?}");
    // The same change again takes the place of the first one.
    let planned = site.plan(&entry, "publish", Some(1), &in_minutes(9)).await;
    assert_eq!(planned.body["planned"].as_array().unwrap().len(), 1);
    assert_eq!(planned.body["planned"][0]["number"], 1);
    let all = site.get("/plans").await;
    assert_eq!(all.body["plans"][0]["title"], "First");

    // Nothing happens early.
    site.test.send_mail().await;
    assert_eq!(
        site.get(&format!("/entries/{entry}")).await.body["live"],
        json!([])
    );

    site.save(&entry, 1, "Second").await;
    site.time_passes().await;
    let read = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(read.body["live"][0]["number"], 1, "{read:?}");
    assert_eq!(read.body["live"][0]["published_by"], "Site Owner");
    assert_eq!(read.body["state"], "changed");
    assert_eq!(read.body["planned"], json!([]));

    let planned = site.plan(&entry, "unpublish", None, &in_minutes(5)).await;
    assert_eq!(planned.status, 201, "{planned:?}");
    site.time_passes().await;
    let read = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(
        (&read.body["live"], &read.body["planned"]),
        (&json!([]), &json!([]))
    );

    let planned = site.plan(&entry, "publish", Some(2), &in_minutes(5)).await;
    let id = text(&planned.body["planned"][0]["id"]);
    let path = format!("/plans/{id}");
    assert_eq!(site.write("DELETE", &path, json!({})).await.status, 204);
    expect(
        &site.write("DELETE", &path, json!({})).await,
        404,
        "not_found",
    );
    site.time_passes().await;
    assert_eq!(
        site.get(&format!("/entries/{entry}")).await.body["live"],
        json!([])
    );

    // Deleting the entry takes its plans along.
    site.plan(&entry, "publish", Some(2), &in_minutes(5)).await;
    let gone = site
        .write("DELETE", &format!("/entries/{entry}"), json!({}))
        .await;
    assert_eq!(gone.body["planned"], json!([]), "{gone:?}");
    let activity = site.get("/activity").await.text;
    for word in [
        "plan.made",
        "plan.cancelled",
        "entry.published",
        "Planned work",
    ] {
        assert!(activity.contains(word), "{word}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_plan_asks_everything_again_when_its_time_comes() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let mut editor = site.join("editor@example.com", "Editor").await;
    let base = site.base.clone();
    let mut plan_by_editor = async |at: &str| {
        let body = json!({ "action": "publish", "environment": "production", "language": "en", "number": 1, "at": at });
        let answer = editor
            .post(&format!("{base}/entries/{entry}/plans"), body)
            .await;
        assert_eq!(answer.status, 201, "{answer:?}");
    };

    // The rule came after the plan.
    plan_by_editor(&in_minutes(5)).await;
    site.needs_review().await;
    site.time_passes().await;
    let plans = site.get("/plans").await;
    assert_eq!(
        plans.body["plans"][0]["failed"], "review_needed",
        "{plans:?}"
    );
    let letter = site.test.letters().last().cloned().unwrap();
    assert!(
        letter.contains("editor@example.com") && letter.contains("planned"),
        "{letter}"
    );
    let body = json!({ "name": "Article" });
    let article = format!("/types/{}", site.article);
    assert_eq!(site.write("PATCH", &article, body).await.status, 200);

    // The person lost the permission.
    plan_by_editor(&in_minutes(5)).await;
    let members = site.get("/members").await.body;
    let members = members["members"].as_array().unwrap();
    let member = members
        .iter()
        .find(|one| one["name"] == "Your Name")
        .unwrap();
    let member = format!("/members/{}", text(&member["id"]));
    assert_eq!(site.write("DELETE", &member, json!({})).await.status, 204);
    site.time_passes().await;
    let plans = site.get("/plans").await;
    assert_eq!(
        plans.body["plans"][0]["failed"], "permission_denied",
        "{plans:?}"
    );
    // Whoever planned it is gone, so the owner hears about it.
    let letter = site.test.letters().last().cloned().unwrap();
    assert!(letter.contains("owner@example.com"), "{letter}");
    assert_eq!(
        site.get(&format!("/entries/{entry}")).await.body["live"],
        json!([])
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_webhook_is_signed_and_holds_no_content() {
    let mut site = Site::new().await;
    let receiver = Receiver::start().await;
    let all = [
        "entry.created",
        "entry.saved",
        "entry.published",
        "entry.unpublished",
        "entry.deleted",
        "entry.restored",
        "review.asked",
        "review.decided",
    ];
    let made = site.hook(&receiver, "production", &all).await;
    let secret = text(&made["secret"]);
    let hook = text(&made["webhook"]["id"]);

    let entry = site.article("First").await;
    site.save(&entry, 1, "Second").await;
    site.publish(&entry, "production", 2).await;
    // Another environment than this webhook listens to.
    site.publish(&entry, "staging", 2).await;
    site.save(&entry, 2, "Third").await;
    site.publish(&entry, "production", 3).await;
    // A change that did not happen is told to nobody.
    expect(
        &site.publish(&entry, "production", 2).await,
        409,
        "changed_meanwhile",
    );
    let ask = json!({ "language": "en", "number": 3 });
    site.post(&format!("/entries/{entry}/review"), ask).await;
    let body = json!({ "environment": "production", "language": "en" });
    site.post(&format!("/entries/{entry}/unpublish"), body.clone())
        .await;
    let body = json!({ "environment": "staging", "language": "en" });
    site.post(&format!("/entries/{entry}/unpublish"), body)
        .await;
    site.write("DELETE", &format!("/entries/{entry}"), json!({}))
        .await;
    site.post(&format!("/entries/{entry}/restore"), json!({}))
        .await;
    site.test.send_mail().await;

    let raw = receiver.seen.lock().unwrap().clone();
    let bytes = STANDARD
        .decode(secret.strip_prefix("whsec_").unwrap())
        .unwrap();
    for (headers, body) in &raw {
        let header = |name: &str| headers[name].to_str().unwrap().to_owned();
        let signed = format!(
            "{}.{}.{body}",
            header("webhook-id"),
            header("webhook-timestamp")
        );
        let mut mac = Hmac::<Sha256>::new_from_slice(&bytes).unwrap();
        mac.update(signed.as_bytes());
        let right = format!("v1,{}", STANDARD.encode(mac.finalize().into_bytes()));
        assert_eq!(header("webhook-signature"), right);
        let sent: i64 = header("webhook-timestamp").parse().unwrap();
        assert!((OffsetDateTime::now_utc().unix_timestamp() - sent).abs() < 60);
        assert!(!body.contains("First") && !body.contains("Third"), "{body}");
    }
    let seen = receiver.take();
    let events: Vec<_> = seen.iter().map(|(_, body)| text(&body["type"])).collect();
    assert_eq!(
        events,
        [
            "entry.created",
            "entry.saved",
            "entry.published",
            "entry.saved",
            "entry.published",
            "review.asked",
            "entry.unpublished",
            "entry.deleted",
            "entry.restored"
        ]
    );
    let data = &seen[4].1["data"];
    assert_eq!(
        data,
        &json!({ "entry": entry, "type": "article", "language": "en", "number": 3, "environment": "production", "slug": "third", "old_slug": "second" })
    );

    let messages = site.get(&format!("/webhooks/{hook}/messages")).await;
    let messages = messages.body["messages"].as_array().unwrap().clone();
    assert_eq!(messages.len(), 9);
    assert!(
        messages
            .iter()
            .all(|one| one["state"] == "delivered" && one["status"] == 204 && one["tries"] == 1)
    );
    // The secret is nowhere, not even as bytes.
    let rows = site.test.as_owner("select w::text from webhooks w").await;
    let row: String = sqlx::Row::get(&rows[0], 0);
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    assert!(!row.contains(&hex) && !row.contains(&secret));
    assert!(!site.get("/webhooks").await.text.contains("whsec_"));

    // Staging shows what production shows, so it hears about both.
    let staging = Receiver::start().await;
    site.hook(&staging, "staging", &["entry.published"]).await;
    site.publish(&entry, "production", 3).await;
    site.publish(&entry, "staging", 3).await;
    site.test.send_mail().await;
    assert_eq!(staging.events().len(), 2);
    assert_eq!(receiver.events().len(), 1);

    // For a day after a change, both secrets sign.
    let renewed = site
        .post(&format!("/webhooks/{hook}/new-secret"), json!({}))
        .await;
    assert_ne!(text(&renewed.body["secret"]), secret);
    assert_eq!(
        site.post(&format!("/webhooks/{hook}/test"), json!({}))
            .await
            .status,
        202
    );
    site.test.send_mail().await;
    let (headers, body) = receiver.take().remove(0);
    assert_eq!(body["type"], "webhook.test");
    assert_eq!(
        headers["webhook-signature"]
            .to_str()
            .unwrap()
            .split(' ')
            .count(),
        2
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_webhook_that_fails_is_tried_again_and_then_switched_off() {
    let mut site = Site::new().await;
    let receiver = Receiver::start().await;
    let made = site.hook(&receiver, "production", &["entry.created"]).await;
    let hook = format!("/webhooks/{}", text(&made["webhook"]["id"]));

    // A redirect is an answer like any other. Nothing follows it.
    receiver.answers(307);
    site.article("First").await;
    site.test.send_mail().await;
    let messages = site.get(&format!("{hook}/messages")).await.body;
    let message = &messages["messages"][0];
    assert_eq!(
        (&message["state"], &message["status"], &message["problem"]),
        (&json!("waiting"), &json!(307), &json!("refused"))
    );
    receiver.answers(200);
    let (first, _) = receiver.take().remove(0);
    site.time_passes().await;
    let (second, _) = receiver.take().remove(0);
    // The same message, so the other side can drop a copy.
    assert_eq!(first["webhook-id"], second["webhook-id"]);
    let again = format!("/webhook-messages/{}/again", text(&message["id"]));
    assert_eq!(site.post(&again, json!({})).await.status, 202);
    site.test.send_mail().await;
    assert_eq!(receiver.take().len(), 1);

    receiver.answers(500);
    site.article("Second").await;
    for _ in 0..16 {
        site.time_passes().await;
    }
    assert_eq!(receiver.take().len(), 14);
    let read = site.get(&hook).await;
    assert_eq!(read.body["off"], "failing", "{read:?}");
    let letter = site.test.letters().last().cloned().unwrap();
    assert!(letter.contains("switched off"), "{letter}");
    site.article("Third").await;
    site.test.send_mail().await;
    assert!(receiver.take().is_empty());
    expect(&site.post(&again, json!({})).await, 409, "webhook_off");
    expect(
        &site.post(&format!("{hook}/test"), json!({})).await,
        409,
        "webhook_off",
    );

    let on = json!({ "name": "Website", "url": receiver.url, "environment": "production", "events": ["entry.created"], "on": true });
    assert_eq!(
        site.write("PATCH", &hook, on).await.body["off"],
        Value::Null
    );
    receiver.answers(410);
    site.article("Fourth").await;
    site.test.send_mail().await;
    assert_eq!(receiver.take().len(), 1);
    assert_eq!(site.get(&hook).await.body["off"], "gone");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_webhook_reaches_no_private_network() {
    let mut site = Site::with(&[]).await;
    let receiver = Receiver::start().await;
    let body = |url: &str| json!({ "name": "Website", "url": url, "environment": "production", "events": ["entry.created"] });
    for (url, problem) in [
        (receiver.url.as_str(), "only_https"),
        ("ftp://www.example.com/", "only_https"),
        ("file:///etc/passwd", "only_https"),
        ("https://name:password@www.example.com/", "invalid_url"),
        ("www.example.com", "invalid_url"),
        ("", "required"),
    ] {
        let answer = site.post("/webhooks", body(url)).await;
        assert_eq!(answer.body["error"]["fields"]["url"], problem, "{url}");
    }
    // Every name leads to 127.0.0.1 in these tests. The others are the same address in other clothes.
    let port = receiver
        .url
        .rsplit(':')
        .next()
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    for host in [
        "www.example.com",
        "127.0.0.1",
        "2130706433",
        "0x7f.1",
        "[::1]",
        "[::ffff:127.0.0.1]",
        "169.254.169.254",
    ] {
        let answer = site
            .post("/webhooks", body(&format!("https://{host}:{port}/")))
            .await;
        assert_eq!(answer.status, 201, "{answer:?}");
    }
    site.article("First").await;
    site.test.send_mail().await;
    assert!(receiver.take().is_empty());
    let forbidden = "select count(*) from webhook_messages where problem = 'forbidden' and status is null and state = 'waiting'";
    assert_eq!(site.test.really(forbidden).await, 7);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_app_does_what_it_may_and_nothing_else() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let base = site.base.clone();
    let (app, token) = site
        .app(&["content.read", "content.create", "content.publish"])
        .await;
    let everywhere = json!({ "name": "Translator", "permissions": ["content.read", "content.create", "content.publish"], "environments": ["production", "development"] });
    let path = format!("/apps/{app}");
    let answer = site.write("PATCH", &path, everywhere).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let browser = site.test.browser();
    let read = call(
        &browser,
        &token,
        "GET",
        &format!("{base}/entries/{entry}"),
        json!({}),
    )
    .await;
    assert_eq!(read.status, 200, "{read:?}");
    let body = json!({ "type": "article", "document": { "headline": "By a program" } });
    let made = call(&browser, &token, "POST", &format!("{base}/entries"), body).await;
    assert_eq!(made.body["changed_by"], "Translator (app)", "{made:?}");

    // A plan of an app runs with what the app may do.
    let body = json!({ "action": "publish", "environment": "production", "language": "en", "number": 1, "at": in_minutes(5) });
    let path = format!("{base}/entries/{entry}/plans");
    assert_eq!(
        call(&browser, &token, "POST", &path, body).await.status,
        201
    );
    site.time_passes().await;
    let read = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(read.body["live"][0]["published_by"], "Translator (app)");

    for (method, path) in [
        ("GET", "/members"),
        ("GET", "/keys"),
        ("GET", "/webhooks"),
        ("GET", "/apps"),
        ("GET", "/roles"),
        ("GET", "/activity"),
        ("DELETE", ""),
        ("POST", "/archive"),
    ] {
        let answer = call(
            &browser,
            &token,
            method,
            &format!("{base}{path}"),
            json!({ "name": "Example site" }),
        )
        .await;
        expect(&answer, 403, "permission_denied");
    }
    // A pass belongs to somebody who is signed in, whatever the app may read.
    let path = format!("{base}/explorer/pass");
    let body = json!({ "environment": "production" });
    let answer = call(&browser, &token, "POST", &path, body).await;
    expect(&answer, 403, "permission_denied");
    // Everything about accounts needs a person.
    for path in [
        "/auth/session",
        "/projects",
        "/account/security",
        "/installation/projects",
    ] {
        expect(
            &call(&browser, &token, "GET", path, json!({})).await,
            401,
            "not_signed_in",
        );
    }
    // Neither does the token borrow the session of a browser, nor the other way round.
    let mut mixed = site.owner.clone();
    let request = mixed
        .request("GET", &format!("{base}/members"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    expect(&mixed.send(request).await, 403, "permission_denied");
    let request = mixed
        .request("POST", &format!("{base}/archive"))
        .header(header::AUTHORIZATION, "Bearer nonsense")
        .body(Body::empty())
        .unwrap();
    expect(&mixed.send(request).await, 401, "key_invalid");

    let other = site.owner.project("Other site").await;
    let foreign = call(
        &browser,
        &token,
        "GET",
        &format!("/projects/{other}"),
        json!({}),
    )
    .await;
    let unknown = call(&browser, &token, "GET", "/projects/nothing-here", json!({})).await;
    expect(&foreign, 404, "not_found");
    expect(&unknown, 404, "not_found");

    // A delivery key is no app token, and an app token is no delivery key.
    let request = Request::get("/delivery/v1/key")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    expect(&mixed.send(request).await, 401, "key_invalid");

    let renewed = site
        .post(&format!("/apps/{app}/new-token"), json!({}))
        .await;
    assert_eq!(renewed.status, 200, "{renewed:?}");
    let new = text(&renewed.body["token"]);
    let path = format!("{base}/entries/{entry}");
    expect(
        &call(&browser, &token, "GET", &path, json!({})).await,
        401,
        "key_invalid",
    );
    assert_eq!(
        call(&browser, &new, "GET", &path, json!({})).await.status,
        200
    );
    let rows = site.test.as_owner("select a::text from apps a").await;
    let row: String = sqlx::Row::get(&rows[0], 0);
    assert!(!row.contains(&new) && !row.contains(&new[7..]));

    assert_eq!(
        site.write("DELETE", &format!("/apps/{app}"), json!({}))
            .await
            .status,
        204
    );
    expect(
        &call(&browser, &new, "GET", &path, json!({})).await,
        401,
        "key_invalid",
    );
    // Its name stays with what it did.
    let read = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(read.body["live"][0]["published_by"], "Translator (app)");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_token_of_an_app_opens_no_route_of_another_project() {
    let mut site = Site::new().await;
    let everything: Vec<_> = Permission::ALL
        .iter()
        .filter(|one| one.fits_an_app())
        .map(|one| one.name())
        .collect();
    let (_, strong) = site.app(&everything).await;
    let (_, weak) = site.app(&["project.read"]).await;
    let other = site.owner.project("Another site").await;
    let browser = site.test.browser();
    let mut checked = 0;
    for (method, path) in all_routes() {
        let Some(path) = path.strip_prefix("/api/v1/projects/{project}/") else {
            continue;
        };
        let nobody = "00000000-0000-0000-0000-000000000000";
        let path: Vec<_> = path
            .split('/')
            .map(|part| if part.starts_with('{') { nobody } else { part })
            .collect();
        let path = path.join("/");
        let foreign = format!("/projects/{other}/{path}");
        let answer = call(&browser, &strong, &method, &foreign, json!({})).await;
        assert!(
            [401, 403, 404].contains(&answer.status.as_u16()),
            "{method} {foreign} {answer:?}"
        );
        assert!(!answer.text.contains("Another site"), "{answer:?}");
        // In its own project, an app without rights changes nothing at all.
        if method != "GET" {
            let own = format!("{}/{path}", site.base);
            let answer = call(&browser, &weak, &method, &own, json!({})).await;
            assert!(!answer.status.is_success(), "{method} {own} {answer:?}");
        }
        checked += 1;
    }
    assert!(checked > 80, "{checked}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_app_never_gets_more_than_its_maker() {
    let mut site = Site::new().await;
    for one in Permission::ALL {
        let body = json!({ "name": "App", "permissions": [one.name()] });
        let answer = site.post("/apps", body).await;
        if one.fits_an_app() {
            assert_eq!(answer.status, 201, "{answer:?}");
        } else {
            assert_eq!(
                answer.body["error"]["fields"]["permissions"], "not_for_apps",
                "{answer:?}"
            );
        }
    }
    let mut developer = site.join("developer@example.com", "Developer").await;
    developer.add_phone().await;
    let base = site.base.clone();
    let list = developer.get(&format!("{base}/apps")).await;
    assert_eq!(
        list.body["may_have"],
        json!([
            "project.read",
            "types.manage",
            "types.publish",
            "content.read"
        ])
    );
    let body = json!({ "name": "App", "permissions": ["content.delete"] });
    expect(
        &developer.post(&format!("{base}/apps"), body).await,
        409,
        "more_than_you",
    );
    let apps = list.body["apps"].as_array().unwrap();
    let strong = apps
        .iter()
        .find(|app| app["permissions"] == json!(["content.delete"]))
        .unwrap();
    let path = format!("{base}/apps/{}", text(&strong["id"]));
    // Its token would be a way around the own role.
    expect(
        &developer
            .post(&format!("{path}/new-token"), json!({}))
            .await,
        409,
        "more_than_you",
    );
    let body = json!({ "name": "App", "permissions": ["content.read"] });
    assert_eq!(developer.write("PATCH", &path, body).await.status, 200);

    // Words that found their way into the table are not believed.
    let (_, token) = site.app(&["content.read"]).await;
    site.test
        .as_owner("update apps set permissions = array['content.read', 'members.read', 'project.settings.update']")
        .await;
    let answer = call(
        &site.owner,
        &token,
        "GET",
        &format!("{base}/members"),
        json!({}),
    )
    .await;
    expect(&answer, 403, "permission_denied");
    // The old check is over: a new token needs a new one.
    site.test
        .as_owner("update sessions set checked_at = now() - interval '11 minutes'")
        .await;
    let body = json!({ "name": "App", "permissions": ["content.read"] });
    expect(&site.post("/apps", body).await, 403, "step_up_required");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_suspended_account_publishes_nothing_later() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let mut editor = site.join("editor@example.com", "Editor").await;
    let path = format!("{}/entries/{entry}/plans", site.base);
    let plan = json!({ "action": "publish", "environment": "production", "language": "en", "number": 1, "at": in_minutes(5) });
    assert_eq!(editor.post(&path, plan).await.status, 201);
    site.test
        .as_owner("update users set status = 'suspended' where email = 'editor@example.com'")
        .await;
    site.time_passes().await;
    let plans = site.get("/plans").await;
    assert_eq!(
        plans.body["plans"][0]["failed"], "permission_denied",
        "{plans:?}"
    );
    let entry = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(entry.body["live"], json!([]));

    // An owner may do everything, but not from a closed account either.
    let entry = site.article("Second").await;
    let plan = site.plan(&entry, "publish", Some(1), &in_minutes(5)).await;
    assert_eq!(plan.status, 201, "{plan:?}");
    let change = "update users set status = 'suspended' where email = 'owner@example.com'";
    site.test.as_owner(change).await;
    site.time_passes().await;
    let live = "select count(*) from published_documents";
    assert_eq!(site.test.really(live).await, 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_plan_waits_for_a_project_that_is_being_archived() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let plan = site.plan(&entry, "publish", Some(1), &in_minutes(5)).await;
    assert_eq!(plan.status, 201, "{plan:?}");
    let mut archive = site.test.database.begin().await.unwrap();
    sqlx::query("update projects set archived_at = now(), archived_by = gen_random_uuid()")
        .execute(&mut *archive)
        .await
        .unwrap();
    let worker = async {
        site.time_passes().await;
    };
    let ((), blocked) = tokio::join!(worker, async {
        let blocked = site.test.until_blocked().await;
        archive.commit().await.unwrap();
        blocked
    });
    assert!(blocked);
    let plans = site.get("/plans").await;
    assert_eq!(
        plans.body["plans"][0]["failed"], "project_archived",
        "{plans:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn parallel_requests_stay_within_the_limits() {
    let site = Site::new().await;
    // One place is left in each list.
    for sql in [
        "insert into webhooks (project_id, id, environment_id, name, url, events, salt)
         select project_id, gen_random_uuid(), id, 'Website', 'https://www.example.com/', '{entry.published}', sha256('a')
         from environments, generate_series(1, 19) where kind = 'production'",
        "insert into apps (project_id, id, name, permissions, finder, token_hash)
         select id, gen_random_uuid(), 'Translator', '{content.read}', lpad(n::text, 8, '0'), sha256('a')
         from projects, generate_series(1, 49) n",
        "insert into roles (project_id, id, name) select id, gen_random_uuid(), 'Role ' || n from projects, generate_series(1, 44) n",
    ] {
        site.test.as_owner(sql).await;
    }
    let hook = json!({ "url": "https://www.example.com/", "environment": "production", "events": ["entry.published"] });
    let app = json!({ "permissions": ["content.read"] });
    let role = json!({ "description": "", "permissions": [] });
    let lists = [
        ("/webhooks", hook, "select count(*) from webhooks", 20),
        ("/apps", app, "select count(*) from apps", 50),
        ("/roles", role, "select count(*) from roles", 50),
    ];
    for (path, body, count, most) in lists {
        let path = format!("{}{path}", site.base);
        let mut all = tokio::task::JoinSet::new();
        for number in 0..6 {
            let (mut browser, path, mut body) = (site.owner.clone(), path.clone(), body.clone());
            body["name"] = json!(format!("New {number}"));
            all.spawn(async move { browser.post(&path, body).await });
        }
        let answers = all.join_all().await;
        let made = answers.iter().filter(|one| one.status == 201).count();
        assert_eq!(site.test.really(count).await, most, "{path}");
        assert_eq!(made, 1, "{path}");
        for refused in answers.iter().filter(|one| one.status != 201) {
            expect(refused, 409, "too_many");
        }
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_new_address_of_a_webhook_needs_a_fresh_check() {
    let mut site = Site::new().await;
    let receiver = Receiver::start().await;
    let hook = site
        .hook(&receiver, "production", &["entry.published"])
        .await;
    let path = format!("/webhooks/{}", text(&hook["webhook"]["id"]));
    site.test
        .as_owner("update sessions set checked_at = now() - interval '11 minutes'")
        .await;
    let body = |name: &str, url: &str| json!({ "name": name, "url": url, "environment": "production", "events": ["entry.published"] });
    let answer = site
        .write("PATCH", &path, body("Shop", "https://other.example.com/"))
        .await;
    expect(&answer, 403, "step_up_required");
    let answer = site
        .write("PATCH", &path, body("Shop", &receiver.url))
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.body["name"], "Shop");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_archived_environment_sends_nothing_that_waited() {
    let mut site = Site::new().await;
    let receiver = Receiver::start().await;
    site.hook(&receiver, "staging", &["entry.published"]).await;
    let entry = site.article("First").await;
    let answer = site.publish(&entry, "staging", 1).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let environments = site.get("/environments").await.body;
    let environments = environments["environments"].as_array().unwrap();
    let staging = environments.iter().find(|one| one["kind"] == "staging");
    let path = format!("/environments/{}/archive", text(&staging.unwrap()["id"]));
    assert_eq!(site.post(&path, json!({})).await.status, 200);
    site.test.send_mail().await;
    assert_eq!(receiver.events(), [""; 0]);
    let failed = "select count(*) from webhook_messages where state = 'failed'";
    assert_eq!(site.test.really(failed).await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn publishing_to_production_needs_its_own_right() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let role =
        |words: &[&str]| json!({ "name": "Writer", "description": "", "permissions": words });
    let made = site
        .post("/roles", role(&["content.read", "content.publish"]))
        .await;
    let role_path = format!("/roles/{}", text(&made.body["id"]));
    let mut writer = site.join("writer@example.com", "Writer").await;
    let at = format!("{}/entries/{entry}", site.base);
    let place =
        |environment: &str| json!({ "environment": environment, "language": "en", "number": 1 });
    let plan = |environment: &str| json!({ "action": "publish", "environment": environment, "language": "en", "number": 1, "at": in_minutes(5) });
    let off = |environment: &str| json!({ "environment": environment, "language": "en" });

    // Everywhere but in production.
    for environment in ["staging", "development"] {
        let done = writer
            .post(&format!("{at}/publish"), place(environment))
            .await;
        assert_eq!(done.status, 200, "{done:?}");
        let done = writer
            .post(&format!("{at}/unpublish"), off(environment))
            .await;
        assert_eq!(done.status, 200, "{done:?}");
    }
    assert_eq!(site.publish(&entry, "production", 1).await.status, 200);
    let refused = writer
        .post(&format!("{at}/publish"), place("production"))
        .await;
    expect(&refused, 403, "permission_denied");
    let refused = writer
        .post(&format!("{at}/unpublish"), off("production"))
        .await;
    expect(&refused, 403, "permission_denied");
    let refused = writer
        .post(&format!("{at}/plans"), plan("production"))
        .await;
    expect(&refused, 403, "permission_denied");
    let planned = site.plan(&entry, "unpublish", None, &in_minutes(9)).await;
    let plans = format!("{}/plans", site.base);
    let of_owner = format!("{plans}/{}", text(&planned.body["planned"][0]["id"]));
    let refused = writer.write("DELETE", &of_owner, json!({})).await;
    expect(&refused, 403, "permission_denied");
    let own = writer.post(&format!("{at}/plans"), plan("staging")).await;
    assert_eq!(own.status, 201, "{own:?}");
    let own = own.body["planned"].as_array().unwrap();
    let own = own
        .iter()
        .find(|one| one["environment"] == "staging")
        .unwrap();
    let own = format!("{plans}/{}", text(&own["id"]));
    assert_eq!(writer.write("DELETE", &own, json!({})).await.status, 204);
    let live = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(
        live.body["live"][0]["environment"], "production",
        "{live:?}"
    );
    assert_eq!(
        site.write("DELETE", &of_owner[site.base.len()..], json!({}))
            .await
            .status,
        204
    );

    // The right for production alone is nothing.
    let half = role(&["content.read", "content.publish_production"]);
    assert_eq!(site.write("PATCH", &role_path, half).await.status, 200);
    for environment in ["production", "staging"] {
        let refused = writer
            .post(&format!("{at}/publish"), place(environment))
            .await;
        expect(&refused, 403, "permission_denied");
    }

    // Planned with the right, and lost before the time came.
    let both = role(&[
        "content.read",
        "content.publish",
        "content.publish_production",
    ]);
    assert_eq!(site.write("PATCH", &role_path, both).await.status, 200);
    let next = site.article("Second").await;
    let at = format!("{}/entries/{next}/plans", site.base);
    for environment in ["production", "staging"] {
        assert_eq!(writer.post(&at, plan(environment)).await.status, 201);
    }
    let less = role(&["content.read", "content.publish"]);
    assert_eq!(site.write("PATCH", &role_path, less).await.status, 200);
    site.time_passes().await;
    let plans = site.get("/plans").await;
    let plans = plans.body["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 1, "{plans:?}");
    assert_eq!(
        json!([plans[0]["environment"], plans[0]["failed"]]),
        json!(["production", "permission_denied"])
    );
    let next = site.get(&format!("/entries/{next}")).await;
    let live = next.body["live"].as_array().unwrap();
    assert_eq!(live.len(), 1, "{live:?}");
    assert_eq!(live[0]["environment"], "staging");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_app_publishes_only_where_it_may() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let words = ["content.read", "content.publish"];
    let (app, token) = site.app(&words).await;
    let path = format!("/apps/{app}");
    let save = |environments: Value| json!({ "name": "Translator", "permissions": words, "environments": environments });
    let shown = async |site: &mut Site| {
        let all = site.get("/apps").await;
        all.body["apps"][0]["environments"].clone()
    };
    assert_eq!(shown(&mut site).await, json!(["development"]));

    let browser = site.test.browser();
    let base = site.base.clone();
    let publish = async |environment: &str| {
        let body = json!({ "environment": environment, "language": "en", "number": 1 });
        let path = format!("{base}/entries/{entry}/publish");
        call(&browser, &token, "POST", &path, body).await
    };
    let plan = async |environment: &str| {
        let body = json!({ "action": "publish", "environment": environment, "language": "en", "number": 1, "at": in_minutes(5) });
        let path = format!("{base}/entries/{entry}/plans");
        call(&browser, &token, "POST", &path, body).await
    };
    assert_eq!(publish("development").await.status, 200);
    for environment in ["staging", "production"] {
        expect(&publish(environment).await, 403, "permission_denied");
        expect(&plan(environment).await, 403, "permission_denied");
    }

    // Planned while production was on the list, and gone from it before the time came.
    let more = save(json!(["production", "staging"]));
    let answer = site.write("PATCH", &path, more).await;
    assert_eq!(
        answer.body["environments"],
        json!(["production", "staging"])
    );
    expect(&publish("development").await, 403, "permission_denied");
    for environment in ["production", "staging"] {
        assert_eq!(plan(environment).await.status, 201);
    }
    assert_eq!(
        site.write("PATCH", &path, save(json!(["staging"])))
            .await
            .status,
        200
    );
    site.time_passes().await;
    let live = site.get(&format!("/entries/{entry}")).await;
    let live = live.body["live"].as_array().unwrap();
    let mut places: Vec<_> = live.iter().map(|one| text(&one["environment"])).collect();
    places.sort();
    assert_eq!(places, ["development", "staging"]);
    let plans = site.get("/plans").await;
    assert_eq!(plans.body["plans"][0]["failed"], "permission_denied");

    // What is not sent stays as it is. Nowhere is no answer.
    let short = json!({ "name": "Import", "permissions": words });
    assert_eq!(site.write("PATCH", &path, short).await.status, 200);
    assert_eq!(shown(&mut site).await, json!(["staging"]));
    let nowhere = site.write("PATCH", &path, save(json!([]))).await;
    assert_eq!(nowhere.body["error"]["fields"]["environments"], "required");
    let other = site.owner.project("Without staging").await;
    let body = save(json!(["staging"]));
    let unknown = site
        .owner
        .post(&format!("/projects/{other}/apps"), body)
        .await;
    assert_eq!(unknown.body["error"]["fields"]["environments"], "unknown");
    let apps = site.owner.get(&format!("/projects/{other}/apps")).await;
    assert_eq!(apps.body["apps"], json!([]));

    // Nobody gives an app more than they have, not even with a new token.
    let rights = ["content.read", "content.publish", "apps.manage"];
    let role = json!({ "name": "Helper", "description": "", "permissions": rights });
    assert_eq!(site.post("/roles", role).await.status, 201);
    let mut helper = site.join("helper@example.com", "Helper").await;
    let at = format!("{base}{path}");
    let live = helper
        .write("PATCH", &at, save(json!(["production"])))
        .await;
    expect(&live, 409, "more_than_you");
    let fine = helper
        .write("PATCH", &at, save(json!(["development"])))
        .await;
    assert_eq!(fine.status, 200, "{fine:?}");
    assert_eq!(
        site.write("PATCH", &path, save(json!(["production"])))
            .await
            .status,
        200
    );
    let token = helper.post(&format!("{at}/new-token"), json!({})).await;
    expect(&token, 409, "more_than_you");

    // One more place is more power, so an old check is not enough.
    site.test
        .as_owner("update sessions set checked_at = now() - interval '11 minutes'")
        .await;
    let more = save(json!(["production", "development"]));
    expect(
        &site.write("PATCH", &path, more).await,
        403,
        "step_up_required",
    );
    let same = save(json!(["production"]));
    assert_eq!(site.write("PATCH", &path, same).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_list_compares_with_the_environment_it_was_asked_for() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let states = async |site: &mut Site| {
        let mut found = Vec::new();
        for environment in ["production", "staging", "development"] {
            let list = site
                .get(&format!("/entries?environment={environment}"))
                .await;
            let state = text(&list.body["entries"][0]["state"]);
            let query = format!("/entries?environment={environment}&state={state}");
            let same = site.get(&query).await;
            assert_eq!(same.body["entries"].as_array().unwrap().len(), 1);
            found.push(state);
        }
        // Without a word about it, the list is about production.
        let list = site.get("/entries").await;
        assert_eq!(text(&list.body["entries"][0]["state"]), found[0]);
        found
    };
    assert_eq!(states(&mut site).await, ["draft", "draft", "draft"]);
    site.publish(&entry, "development", 1).await;
    assert_eq!(states(&mut site).await, ["draft", "draft", "live"]);
    // Staging has no copy of its own, so its websites get that of production.
    site.publish(&entry, "production", 1).await;
    assert_eq!(states(&mut site).await, ["live", "live", "live"]);
    site.save(&entry, 1, "Second").await;
    assert_eq!(states(&mut site).await, ["changed", "changed", "changed"]);
    // Whichever is newer counts, as it does for the websites.
    site.publish(&entry, "production", 2).await;
    assert_eq!(states(&mut site).await, ["live", "live", "live"]);
    site.save(&entry, 2, "Third").await;
    site.publish(&entry, "development", 3).await;
    assert_eq!(states(&mut site).await, ["changed", "changed", "live"]);
    let unknown = site.get("/entries?environment=live").await;
    assert_eq!(unknown.status, 400, "{unknown:?}");
}
