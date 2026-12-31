//! Releases: types and entries that move from one environment to another, all together or not at all.

mod common;

use axum::http::{Request, header};
use common::{Answer, Browser, Test, wait};
use serde_json::{Value, json};

const NOBODY: &str = "00000000-0000-0000-0000-000000000000";

fn text(value: &Value) -> String {
    value.as_str().expect("text").to_owned()
}

fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(answer.status.as_u16(), status, "{answer:?}");
    assert_eq!(answer.body["error"]["code"], code, "{answer:?}");
}

struct Site {
    test: Test,
    owner: Browser,
    project: String,
    base: String,
    article: String,
    /// The headline, the address and the subtitle.
    fields: [String; 3],
}

impl Site {
    /// A project whose production has the type `article`, as an old one has after the update.
    async fn new() -> Self {
        let mut site = Self::fresh().await;
        let base = site.base.clone();
        site.owner
            .release_types(&site.test, &base, "production")
            .await;
        site
    }

    /// A project where nothing was released yet.
    async fn fresh() -> Self {
        let test = Test::new().await;
        let mut owner = test.set_up().await;
        owner.add_phone().await;
        let project = owner.project("Example site").await;
        let mut site = Self {
            test,
            owner,
            base: format!("/projects/{project}"),
            project,
            article: String::new(),
            fields: Default::default(),
        };
        let staging = json!({ "kind": "staging" });
        assert_eq!(site.post("/environments", staging).await.status, 201);
        let article = site.add_type("collection", "article").await;
        let headline = site.field(&article, "headline", json!({ "kind": "text" }), true);
        let headline = headline.await;
        let address = site.field(&article, "address", json!({ "kind": "slug" }), false);
        let address = address.await;
        let subtitle = site.field(&article, "subtitle", json!({ "kind": "text" }), false);
        site.fields = [headline, address, subtitle.await];
        site.article = article;
        site.test.send_mail().await;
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

    async fn add_type(&mut self, kind: &str, key: &str) -> String {
        let body = json!({ "kind": kind, "key": key, "name": key });
        let answer = self.post("/types", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["id"])
    }

    async fn field(&mut self, of: &str, key: &str, shape: Value, required: bool) -> String {
        let body = json!({ "key": key, "name": key, "shape": shape, "localized": key == "headline" || key == "address", "required": required });
        let answer = self.post(&format!("/types/{of}/fields"), body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        let fields = answer.body["fields"].as_array().unwrap();
        let found = fields.iter().find(|field| field["key"] == key).unwrap();
        text(&found["id"])
    }

    async fn entry(&mut self, of: &str, document: Value) -> String {
        let body = json!({ "type": of, "document": document });
        let answer = self.post("/entries", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["id"])
    }

    /// Written and published to development.
    async fn article(&mut self, name: &str) -> String {
        let document =
            json!({ "headline": name, "address": name.to_lowercase(), "subtitle": "Below" });
        let entry = self.entry("article", document).await;
        self.publish(&entry, "development", 1).await;
        entry
    }

    async fn save(&mut self, entry: &str, language: &str, number: i32, document: Value) {
        let body = json!({ "language": language, "number": number, "document": document });
        let answer = self.post(&format!("/entries/{entry}/document"), body).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    async fn try_to_publish(&mut self, entry: &str, environment: &str, number: i32) -> Answer {
        let body = json!({ "environment": environment, "language": "en", "number": number });
        self.post(&format!("/entries/{entry}/publish"), body).await
    }

    async fn publish(&mut self, entry: &str, environment: &str, number: i32) -> Answer {
        let answer = self.try_to_publish(entry, environment, number).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        answer
    }

    async fn promotions(&mut self, to: &str) -> String {
        let base = self.base.clone();
        let to = self.owner.environment(&base, to).await;
        format!("/environments/{to}/promotions")
    }

    async fn check(&mut self, to: &str, types: &[&str], entries: &[&str]) -> Answer {
        let path = self.promotions(to).await;
        self.post(&format!("{path}/check"), chosen(types, entries))
            .await
    }

    /// Checks it and starts it. The worker has not seen it yet.
    async fn start(&mut self, to: &str, types: &[&str], entries: &[&str]) -> String {
        let summary = self.check(to, types, entries).await;
        assert_eq!(summary.body["problems"], json!([]), "{summary:?}");
        let body = start(types, entries, &summary.body["seen"]);
        let path = self.promotions(to).await;
        let started = self.post(&path, body).await;
        assert_eq!(started.status, 202, "{started:?}");
        assert_eq!(started.body["state"], "waiting");
        text(&started.body["id"])
    }

    async fn ended(&mut self, id: &str) -> Value {
        self.test.send_mail().await;
        self.get(&format!("/releases/{id}")).await.body
    }

    async fn release(&mut self, to: &str, types: &[&str], entries: &[&str]) -> Value {
        let id = self.start(to, types, entries).await;
        let release = self.ended(&id).await;
        assert_eq!(release["state"], "finished", "{release}");
        release
    }

    async fn key(&mut self, environment: &str) -> String {
        let body = json!({ "name": "Website", "kind": "secret", "environment": environment, "drafts": false, "lifetime": "180_days" });
        let answer = self.post("/keys", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["key"])
    }

    /// As a website reads it.
    async fn read(&self, key: &str, path: &str) -> Answer {
        let request = Request::builder()
            .uri(format!("/delivery/v1{path}"))
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {key}"))
            .body(axum::body::Body::empty())
            .unwrap();
        self.test.browser().send(request).await
    }

    async fn person(&mut self, email: &str, permissions: &[&str]) -> (Browser, String) {
        let mut person = self.test.member(email).await;
        let role = json!({ "name": email, "description": "", "permissions": permissions });
        let made = self.post("/roles", role).await;
        assert_eq!(made.status, 201, "{made:?}");
        let project = self.project.clone();
        let role = self.owner.role(&project, email).await;
        let body = json!({ "email": email, "role_id": role });
        assert_eq!(self.post("/invitations", body).await.status, 201);
        let token = json!({ "token": self.test.token().await });
        assert_eq!(person.post("/invitations/accept", token).await.status, 200);
        (person, role)
    }
}

fn chosen(types: &[&str], entries: &[&str]) -> Value {
    json!({ "from": "development", "types": types, "entries": entries })
}

fn start(types: &[&str], entries: &[&str], seen: &Value) -> Value {
    let mut body = chosen(types, entries);
    body["id"] = json!(uuid::Uuid::now_v7());
    body["seen"] = seen.clone();
    body
}

/// Each problem as its word and what it is about.
fn problems(answer: &Value) -> Vec<String> {
    let found = answer["problems"].as_array().unwrap();
    found
        .iter()
        .map(|found| {
            let of = found["path"].as_str().or(found["type"].as_str());
            let title = found["title"].as_str().unwrap_or("-");
            format!(
                "{} {title} {}",
                found["problem"].as_str().unwrap(),
                of.unwrap_or("-")
            )
        })
        .collect()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_retired_field_stays_live_until_released() {
    let mut site = Site::new().await;
    let key = site.key("production").await;
    let own = site.key("development").await;
    let entry = site.article("First").await;
    site.publish(&entry, "production", 1).await;
    let subtitle = site.fields[2].clone();
    let retired = site
        .post(&format!("/fields/{subtitle}/retire"), json!({}))
        .await;
    assert_eq!(retired.status, 200, "{retired:?}");
    let article = site.article.clone();
    let summary = json!({ "kind": "text" });
    site.field(&article, "summary", summary, false).await;

    // Development shows it at once, production as if nothing had happened.
    let path = "/content/article/first";
    let content = async |site: &Site, key: &str| {
        let answer = site.read(key, path).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.body["content"].clone()
    };
    assert!(content(&site, &own).await.get("subtitle").is_none());
    assert_eq!(content(&site, &key).await["subtitle"], "Below");
    let by_field = site
        .read(&key, "/content/article?where.subtitle=Below")
        .await;
    assert_eq!(by_field.body["total"], 1, "{by_field:?}");

    // A field that is not released stays behind, and the answer says so.
    let document = json!({ "headline": "First", "address": "first", "summary": "In short" });
    site.save(&entry, "en", 1, document).await;
    let published = site.publish(&entry, "production", 2).await;
    assert_eq!(published.body["left_out"], json!(["summary"]));
    assert_eq!(published.body["entry"]["live"][0]["left_out"], true);
    assert_eq!(published.body["entry"]["state"], "changed");
    assert!(content(&site, &key).await.get("summary").is_none());
    let list = site.read(&key, "/content/article?where.summary=x").await;
    expect(&list, 422, "invalid_fields");

    let found = site.promotions("production").await;
    let found = site.get(&format!("{found}?from=development")).await.body;
    assert_eq!(found["types"][0]["state"], "changed", "{found}");
    let changes = found["types"][0]["changes"].as_array().unwrap();
    let changes: Vec<_> = changes
        .iter()
        .map(|field| json!([field["name"], field["change"]]))
        .collect();
    assert_eq!(
        changes,
        [json!(["subtitle", "retired"]), json!(["summary", "new"])]
    );

    let second = site.article("Second").await;
    site.publish(&second, "production", 1).await;
    let checked = site.check("production", &[&article], &[]).await.body;
    assert_eq!(checked["types"][0]["changes"][0]["filled_in"], 1);
    let release = site.release("production", &[&article], &[]).await;
    assert_eq!(release["moved_types"][0]["changes"][1]["change"], "new");
    let there = site.read(&key, "/content/article/second").await;
    assert_eq!(
        there.body["content"],
        json!({ "headline": "Second", "address": "second" })
    );
    // It was left out of the copy, so it comes with the next time somebody publishes.
    assert!(content(&site, &key).await.get("summary").is_none());
    let published = site.publish(&entry, "production", 2).await;
    assert_eq!(published.body["left_out"], json!([]));
    assert_eq!(published.body["entry"]["state"], "live");
    assert_eq!(content(&site, &key).await["summary"], "In short");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn production_gets_its_types_with_the_first_release() {
    let mut site = Site::fresh().await;
    let article = site.article.clone();
    let key = site.key("production").await;
    let entry = site.article("First").await;
    for environment in ["production", "staging"] {
        let refused = site.try_to_publish(&entry, environment, 1).await;
        expect(&refused, 409, "types_not_released");
    }
    let at = time::OffsetDateTime::now_utc() + time::Duration::HOUR;
    let at = at
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let plan = json!({ "action": "publish", "environment": "production", "language": "en", "number": 1, "at": at });
    let refused = site.post(&format!("/entries/{entry}/plans"), plan).await;
    expect(&refused, 409, "types_not_released");
    expect(&site.read(&key, "/content/article").await, 404, "not_found");

    // The entry alone does not fit, and the answer says that its type can come along.
    let checked = site.check("production", &[], &[&entry]).await.body;
    assert_eq!(problems(&checked), ["types_not_released First article"]);
    assert_eq!(checked["problems"][0]["can_add"], true);
    assert_eq!(checked["seen"], Value::Null);

    let release = site.release("production", &[&article], &[&entry]).await;
    assert_eq!(release["number"], 1);
    assert_eq!(release["moved_types"][0]["state"], "new");
    assert_eq!(release["moved_entries"][0]["title"], "First");
    let there = site.read(&key, "/content/article/first").await;
    assert_eq!(there.body["content"]["subtitle"], "Below", "{there:?}");

    let base = site.base.clone();
    let production = site.owner.environment(&base, "production").await;
    let path = format!("/environments/{production}");
    let production = site.get(&path).await.body;
    assert_eq!(production["released"]["types"], 1);
    assert_eq!(production["released"]["number"], 1);
    assert_eq!(production["last_release"]["state"], "finished");
    // Staging also shows the content of production, but not in a form that nobody released there.
    let staging = site.key("staging").await;
    expect(
        &site.read(&staging, "/content/article/first").await,
        404,
        "not_found",
    );
    let nothing = site.get("/environments").await.body;
    assert_eq!(nothing["environments"][1]["released"], Value::Null);
    assert_eq!(nothing["environments"][2]["released"], Value::Null);
    // There are no types of their own in development.
    let refused = site.check("development", &[&article], &[]).await;
    expect(&refused, 422, "invalid_fields");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_summary_names_every_problem_at_once() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let quote = site.add_type("component", "quote").await;
    site.field(&quote, "text", json!({ "kind": "text" }), true)
        .await;
    let parts = json!({ "kind": "component", "component": "quote" });
    site.field(&article, "quote", parts, false).await;
    let links = json!({ "kind": "reference", "types": ["article"], "many": true });
    site.field(&article, "related", links, false).await;
    let answer = site.post("/languages", json!({ "code": "de" })).await;
    assert!(answer.status.is_success(), "{answer:?}");

    let hidden = site.entry("article", json!({ "headline": "Hidden" })).await;
    let other = site.article("Other").await;
    let one = json!({ "headline": "One", "address": "one", "related": [other, hidden] });
    let one = site.entry("article", one).await;
    site.publish(&one, "development", 1).await;
    // Its address belongs to somebody else in production.
    let owner = site.article("Address").await;
    site.publish(&owner, "production", 1).await;
    site.save(&owner, "en", 1, json!({ "headline": "Address" }))
        .await;
    site.publish(&owner, "development", 2).await;
    let taker = json!({ "headline": "Taker", "address": "address" });
    let taker = site.entry("article", taker).await;
    site.publish(&taker, "development", 1).await;

    let checked = site
        .check("production", &[&article], &[&one, &taker])
        .await
        .body;
    assert_eq!(
        problems(&checked),
        [
            "component_missing - article",
            "link_missing One related",
            "link_missing One related",
            "taken_live Taker address",
        ],
        "{checked}"
    );
    let found = checked["problems"].as_array().unwrap();
    let help: Vec<_> = found
        .iter()
        .map(|found| json!([found["other_type"], found["other_title"], found["can_add"]]))
        .collect();
    assert_eq!(
        help,
        [
            json!(["quote", null, true]),
            json!([null, "Other", true]),
            json!([null, "Hidden", false]),
            json!([null, "Address", false]),
        ]
    );

    // Whoever has the address moves too, so it is free by then. Links to entries of the same release are fine.
    site.publish(&hidden, "development", 1).await;
    let all = [
        one.as_str(),
        other.as_str(),
        hidden.as_str(),
        taker.as_str(),
        owner.as_str(),
    ];
    let types = [article.as_str(), quote.as_str()];
    let checked = site.check("production", &types, &all).await.body;
    assert_eq!(checked["problems"], json!([]), "{checked}");
    site.release("production", &types, &all).await;
    let key = site.key("production").await;
    let taken = site.read(&key, "/content/article/address").await;
    assert_eq!(taken.body["id"], json!(taker));

    // German needs the main language, and what is not published there cannot move.
    let entry = site.article("Late").await;
    site.save(&entry, "de", 0, json!({ "headline": "Spät" }))
        .await;
    let german = json!({ "environment": "development", "language": "de", "number": 1 });
    let path = format!("/entries/{entry}");
    assert_eq!(
        site.post(&format!("{path}/publish"), german).await.status,
        200
    );
    let checked = site.check("production", &[], &[&entry]).await.body;
    assert_eq!(checked["problems"], json!([]), "{checked}");
    assert_eq!(
        checked["entries"][0]["languages"].as_array().unwrap().len(),
        2
    );
    let place = json!({ "environment": "development", "language": "en" });
    site.post(&format!("{path}/unpublish"), place).await;
    let checked = site.check("production", &[], &[&entry]).await.body;
    assert_eq!(problems(&checked), ["not_published Late -"]);

    for (body, field) in [
        (chosen(&[], &[]), "entries"),
        (chosen(&[NOBODY], &[]), "types"),
        (json!({ "from": "production", "entries": [entry] }), "from"),
        (
            json!({ "from": "development", "entries": vec![entry.as_str(); 1001] }),
            "entries",
        ),
    ] {
        let path = site.promotions("production").await;
        let refused = site.post(&format!("{path}/check"), body).await;
        expect(&refused, 422, "invalid_fields");
        assert!(
            refused.body["error"]["fields"].get(field).is_some(),
            "{refused:?}"
        );
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_is_all_or_nothing() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let key = site.key("production").await;
    let one = site.article("One").await;
    let two = site.article("Two").await;
    site.field(&article, "summary", json!({ "kind": "text" }), false)
        .await;
    let id = site.start("production", &[&article], &[&one, &two]).await;
    // One of them goes away while the release waits.
    let path = format!("/entries/{two}");
    let place = json!({ "environment": "development", "language": "en" });
    site.post(&format!("{path}/unpublish"), place).await;
    assert_eq!(site.write("DELETE", &path, json!({})).await.status, 200);

    let release = site.ended(&id).await;
    assert_eq!(release["state"], "failed", "{release}");
    assert_eq!(problems(&release), ["entry_deleted Two -"]);
    let nothing = site.read(&key, "/content/article").await;
    assert_eq!(nothing.body["total"], 0, "{nothing:?}");
    let copies = "select count(*) from environment_types";
    assert_eq!(site.test.really(copies).await, 1);
    let kept = site
        .test
        .really(
            "select count(*) from releases where problems::text like '%Two%' or problems::text like '%two%'",
        )
        .await;
    assert_eq!(kept, 0, "a title was saved");

    // The same without the one that is gone.
    let release = site.release("production", &[&article], &[&one]).await;
    assert_eq!(release["number"], 3);
    assert_eq!(site.test.really(copies).await, 2);
    let there = site.read(&key, "/content/article").await;
    assert_eq!(there.body["total"], 1, "{there:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn exactly_the_version_of_the_summary_goes_live() {
    let mut site = Site::new().await;
    let key = site.key("production").await;
    let entry = site.article("First").await;
    let id = site.start("production", &[], &[&entry]).await;
    // Somebody writes on and publishes it to development before the worker comes.
    let newer = json!({ "headline": "Newer", "address": "first" });
    site.save(&entry, "en", 1, newer.clone()).await;
    site.publish(&entry, "development", 2).await;
    let release = site.ended(&id).await;
    assert_eq!(release["state"], "finished", "{release}");
    assert_eq!(release["moved_entries"][0]["number"], 1);
    let there = site.read(&key, "/content/article/first").await;
    assert_eq!(there.body["content"]["headline"], "First");

    // Before it starts, the same change means looking at the summary again.
    let checked = site.check("production", &[], &[&entry]).await.body;
    assert_eq!(
        checked["entries"][0]["languages"][0],
        json!({ "language": "en", "number": 2, "before": 1 })
    );
    site.save(&entry, "en", 2, json!({ "headline": "Newest" }))
        .await;
    site.publish(&entry, "development", 3).await;
    let path = site.promotions("production").await;
    for seen in [checked["seen"].clone(), json!("")] {
        let late = site.post(&path, start(&[], &[&entry], &seen)).await;
        expect(&late, 409, "changed_meanwhile");
    }
    assert_eq!(site.test.really("select count(*) from releases").await, 2);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_names_the_address_that_all_languages_share() {
    let mut site = Site::new().await;
    let answer = site.post("/languages", json!({ "code": "de" })).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let page = site.add_type("collection", "page").await;
    for (key, kind, localized) in [("headline", "text", true), ("path", "slug", false)] {
        let body =
            json!({ "key": key, "name": key, "shape": { "kind": kind }, "localized": localized });
        let answer = site.post(&format!("/types/{page}/fields"), body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
    }
    for place in ["staging", "production"] {
        site.release(place, &[&page], &[]).await;
    }
    for place in ["production", "staging"] {
        let hook = json!({ "name": place, "url": "https://www.example.com/", "environment": place, "events": ["entry.published"] });
        assert_eq!(site.post("/webhooks", hook).await.status, 201);
    }
    let first = json!({ "headline": "First", "path": "first" });
    let entry = site.entry("page", first).await;
    site.save(&entry, "de", 0, json!({ "headline": "Erster" }))
        .await;
    site.publish(&entry, "development", 1).await;
    let path = format!("/entries/{entry}/publish");
    let german = |to| json!({ "environment": to, "language": "de", "number": 1 });
    let answer = site.post(&path, german("development")).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    site.release("production", &[], &[&entry]).await;

    // Staging has only the translation, and gets the main language from production.
    let answer = site.post(&path, german("staging")).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let named = "select count(*) from webhook_messages where body::json -> 'data' ->> 'language' = 'de' and body::json -> 'data' ->> 'slug' is not null";
    // Staging also shows production, so its webhook hears of both.
    assert_eq!(site.test.really(named).await, 3);
    for place in ["production", "staging"] {
        let key = site.key(place).await;
        let there = site.read(&key, "/content/page/first?language=de").await;
        assert_eq!(there.body["content"]["headline"], "Erster", "{there:?}");
        assert_eq!(there.body["slug"], "first");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_runs_once() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let hook = json!({ "name": "Website", "url": "https://www.example.com/", "environment": "production", "events": ["entry.published"] });
    assert_eq!(site.post("/webhooks", hook).await.status, 201);
    let summary = site.check("production", &[], &[&entry]).await;
    let body = start(&[], &[&entry], &summary.body["seen"]);
    let path = site.promotions("production").await;
    let (mut one, mut two) = (site.owner.clone(), site.owner.clone());
    let path = format!("{}{path}", site.base);
    let (first, second) =
        tokio::join!(one.post(&path, body.clone()), two.post(&path, body.clone()));
    assert_eq!((first.status, second.status), (first.status, first.status));
    assert_eq!(first.status, 202, "{first:?}");
    assert_eq!(first.body["number"], second.body["number"]);
    let id = text(&first.body["id"]);
    let release = site.ended(&id).await;
    assert_eq!(release["state"], "finished", "{release}");

    // The worker can lose its answer and take the same job again.
    let live = "select (extract(epoch from published_at) * 1000000)::bigint from published_documents d join environments e on e.id = d.environment_id where e.kind = 'production'";
    let before = site.test.really(live).await;
    site.test
        .as_owner("update outbox_jobs set done_at = null, run_at = now(), payload = (select jsonb_build_object('project', project_id, 'release', id) from releases where number = 2) where kind = 'run_release' and id = (select max(id::text)::uuid from outbox_jobs where kind = 'run_release')")
        .await;
    assert_eq!(site.ended(&id).await["state"], "finished");
    assert_eq!(site.test.really(live).await, before);
    let third = site.owner.post(&path, body).await;
    assert_eq!(third.body["state"], "finished", "{third:?}");
    for (sql, many) in [
        ("select count(*) from releases where number = 2", 1),
        (
            "select count(*) from webhook_messages where event = 'entry.published'",
            1,
        ),
        (
            "select count(*) from audit_events where action = 'release.started'",
            2,
        ),
        (
            "select count(*) from audit_events where action = 'release.finished'",
            2,
        ),
    ] {
        assert_eq!(site.test.really(sql).await, many, "{sql}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_releases_to_one_place_come_one_after_the_other() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let id = site.start("production", &[], &[&entry]).await;
    // Another worker is in the middle of a release to the same environment.
    let mut other = site.test.database.begin().await.unwrap();
    sqlx::query(
        "select set_config('rushwork.project', (select id::text from projects limit 1), true)",
    )
    .execute(&mut *other)
    .await
    .unwrap();
    sqlx::query("select 1 from environments where kind = 'production' for no key update")
        .execute(&mut *other)
        .await
        .unwrap();
    let (blocked, ()) = tokio::join!(
        async {
            let blocked = site.test.until_blocked().await;
            let live = "select count(*) from published_documents d join environments e on e.id = d.environment_id where e.kind = 'production'";
            assert_eq!(site.test.really(live).await, 0);
            other.commit().await.unwrap();
            blocked
        },
        site.test.send_mail()
    );
    assert!(blocked);
    assert_eq!(site.ended(&id).await["state"], "finished");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_needs_the_right_for_each_part() {
    let mut site = Site::fresh().await;
    let (article, entry) = (site.article.clone(), site.article("First").await);
    let types = json!({ "from": "development", "types": [article] });
    let entries = json!({ "from": "development", "entries": [entry] });
    let production = site.promotions("production").await;
    let production = format!("{}{production}", site.base);
    let staging = site.promotions("staging").await;
    let staging = format!("{}{staging}", site.base);
    for (number, (rights, may)) in [
        (vec!["content.read"], [false; 4]),
        (vec!["content.read", "types.manage"], [false; 4]),
        (vec!["content.read", "types.publish"], [false; 4]),
        (
            vec!["content.read", "types.manage", "types.publish"],
            [false, false, true, false],
        ),
        (
            vec!["content.read", "content.publish"],
            [false, false, false, true],
        ),
        (
            vec![
                "content.read",
                "content.publish",
                "content.publish_production",
            ],
            [false, true, false, true],
        ),
        (
            vec![
                "content.read",
                "content.publish",
                "types.manage",
                "types.publish",
            ],
            [false, false, true, true],
        ),
        (
            vec![
                "content.read",
                "content.publish",
                "content.publish_production",
                "types.manage",
                "types.publish",
            ],
            [true; 4],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let email = format!("person{number}@example.com");
        let (mut person, _) = site.person(&email, &rights).await;
        let cases = [
            (&production, &types),
            (&production, &entries),
            (&staging, &types),
            (&staging, &entries),
        ];
        for ((path, body), may) in cases.into_iter().zip(may) {
            let checked = person.post(&format!("{path}/check"), body.clone()).await;
            let mut start = body.clone();
            start["id"] = json!(uuid::Uuid::now_v7());
            start["seen"] = json!("");
            let started = person.post(path, start).await;
            if may {
                assert_eq!(checked.status, 200, "{rights:?} {body} {checked:?}");
                expect(&started, 409, "changed_meanwhile");
            } else {
                expect(&checked, 403, "permission_denied");
                expect(&started, 403, "permission_denied");
            }
        }
        // Everyone who reads content sees what moved.
        let list = person.get(&format!("{}/releases", site.base)).await;
        assert_eq!(list.status, 200, "{list:?}");
    }
    // Whoever may publish and change types, but reads nothing, learns no title this way.
    let rights = ["types.manage", "types.publish", "content.publish"];
    let (mut blind, _) = site.person("blind@example.com", &rights).await;
    for body in [&types, &entries] {
        let refused = blind.post(&format!("{staging}/check"), body.clone()).await;
        expect(&refused, 403, "permission_denied");
        let mut start = body.clone();
        start["id"] = json!(NOBODY);
        start["seen"] = json!("");
        let refused = blind.post(&staging, start).await;
        expect(&refused, 403, "permission_denied");
    }
    for path in ["/releases".to_owned(), format!("/releases/{}", NOBODY)] {
        let refused = blind.get(&format!("{}{path}", site.base)).await;
        expect(&refused, 403, "permission_denied");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_asks_for_rights_again() {
    let mut site = Site::new().await;
    let rights = [
        "content.read",
        "content.publish",
        "content.publish_production",
        "types.manage",
        "types.publish",
    ];
    let (mut person, role) = site.person("publisher@example.com", &rights).await;
    let user = person.me().await;
    let article = site.article.clone();
    let key = site.key("production").await;
    let path = site.promotions("production").await;
    let path = format!("{}{path}", site.base);
    let mut number = 0;
    let mut started = async |site: &mut Site, person: &mut Browser, with_types: bool| {
        number += 1;
        let entry = site.article(&format!("Entry{number}")).await;
        let types: Vec<&str> = if with_types {
            let name = format!("field{number}");
            site.field(&article, &name, json!({ "kind": "text" }), false)
                .await;
            vec![&article]
        } else {
            Vec::new()
        };
        let chosen = chosen(&types, &[&entry]);
        let summary = person.post(&format!("{path}/check"), chosen).await;
        assert_eq!(summary.body["problems"], json!([]), "{summary:?}");
        let body = start(&types, &[&entry], &summary.body["seen"]);
        let answer = person.post(&path, body).await;
        assert_eq!(answer.status, 202, "{answer:?}");
        text(&answer.body["id"])
    };
    let role_path = format!("/roles/{role}");
    let give = |permissions: &[&str]| json!({ "name": "publisher@example.com", "description": "", "permissions": permissions });

    for (with_types, left) in [
        (
            false,
            vec!["content.read", "content.publish", "types.manage"],
        ),
        (
            true,
            vec![
                "content.read",
                "content.publish",
                "content.publish_production",
                "types.manage",
            ],
        ),
    ] {
        let id = started(&mut site, &mut person, with_types).await;
        let less = site.write("PATCH", &role_path, give(&left)).await;
        assert_eq!(less.status, 200, "{less:?}");
        let release = site.ended(&id).await;
        assert_eq!(release["state"], "failed", "{release}");
        assert_eq!(release["problems"][0]["problem"], "permission_denied");
        site.write("PATCH", &role_path, give(&rights)).await;
    }
    // A suspended account keeps its role, and changes nothing all the same.
    let id = started(&mut site, &mut person, false).await;
    let suspend = "update users set status = 'suspended' where email = 'publisher@example.com'";
    site.test.as_owner(suspend).await;
    assert_eq!(
        site.ended(&id).await["problems"][0]["problem"],
        "permission_denied"
    );
    let open = "update users set status = 'active'";
    site.test.as_owner(open).await;
    person
        .sign_in("publisher@example.com", common::PASSWORD)
        .await;
    // Nor does somebody who left the project, or anybody while it is archived.
    let id = started(&mut site, &mut person, true).await;
    let gone = site
        .write("DELETE", &format!("/members/{user}"), json!({}))
        .await;
    assert!(gone.status.is_success(), "{gone:?}");
    assert_eq!(
        site.ended(&id).await["problems"][0]["problem"],
        "permission_denied"
    );
    let entry = site.article("Archived").await;
    let id = site.start("production", &[], &[&entry]).await;
    site.post("/archive", json!({})).await;
    assert_eq!(
        site.ended(&id).await["problems"][0]["problem"],
        "project_archived"
    );
    site.post("/reopen", json!({})).await;
    let nothing = site.read(&key, "/content/article").await;
    assert_eq!(nothing.body["total"], 0, "{nothing:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_withdrawn_approval_stops_a_release() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let body = json!({ "name": "Article", "needs_review": true });
    let path = format!("/types/{article}");
    assert_eq!(site.write("PATCH", &path, body).await.status, 200);
    let rights = ["content.read", "content.review"];
    let (mut reviewer, _) = site.person("reviewer@example.com", &rights).await;
    let entry = site.article("First").await;
    let checked = site.check("production", &[], &[&entry]).await.body;
    assert_eq!(problems(&checked), ["review_needed First -"]);
    // Staging is the place to try things out.
    let checked = site.check("staging", &[&article], &[&entry]).await.body;
    assert_eq!(checked["problems"], json!([]), "{checked}");

    let decision = format!("{}/entries/{entry}/review/decision", site.base);
    let say = |what: &str| json!({ "language": "en", "number": 1, "decision": what });
    let approved = reviewer.post(&decision, say("approved")).await;
    assert_eq!(approved.status, 200, "{approved:?}");
    let checked = site.check("production", &[], &[&entry]).await.body;
    assert_eq!(
        checked["entries"][0]["languages"][0]["approved_by"],
        "Your Name"
    );
    let id = site.start("production", &[], &[&entry]).await;
    reviewer.post(&decision, say("changes_wanted")).await;
    let release = site.ended(&id).await;
    assert_eq!(release["state"], "failed");
    assert_eq!(problems(&release), ["review_needed First -"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_moves_no_secret() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    site.key("development").await;
    let hook = json!({ "name": "Website", "url": "https://www.example.com/", "environment": "development", "events": ["entry.created"] });
    assert_eq!(site.post("/webhooks", hook).await.status, 201);
    let place = json!({ "host": "www.example.com", "environment": "development" });
    assert_eq!(site.post("/websites", place).await.status, 201);
    let app = json!({ "name": "Import", "permissions": ["content.read"] });
    assert_eq!(site.post("/apps", app).await.status, 201);
    // Everything that belongs to one environment, as one text.
    let all = "select (hashtextextended(coalesce(string_agg(line, ' ' order by line), ''), 0)) from (
        select row_to_json(k)::text as line from api_keys k union all select row_to_json(w)::text from webhooks w
        union all select row_to_json(s)::text from websites s union all select row_to_json(a)::text from apps a
        union all select row_to_json(x)::text from app_environments x union all select row_to_json(e)::text from environments e) every_line";
    // The worker looks for the DNS record of a new website first.
    site.test.send_mail().await;
    let before = site.test.really(all).await;
    let release = site.release("production", &[], &[&entry]).await;
    assert_eq!(site.test.really(all).await, before);
    let summary = release.to_string();
    for secret in ["rw_", "whsec_", "example.com"] {
        assert!(!summary.contains(secret), "{secret}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_entries_can_swap_their_addresses() {
    let mut site = Site::new().await;
    let key = site.key("production").await;
    let hook = json!({ "name": "Website", "url": "https://www.example.com/", "environment": "production", "events": ["entry.published"] });
    let (one, two) = (site.article("One").await, site.article("Two").await);
    site.release("production", &[], &[&one, &two]).await;
    assert_eq!(site.post("/webhooks", hook).await.status, 201);
    // Development has to let go of an address first. A release moves both at the same moment.
    for (entry, address) in [(&one, "three"), (&two, "one"), (&one, "two")] {
        let number = site.get(&format!("/entries/{entry}")).await.body["versions"][0]["number"]
            .as_i64()
            .unwrap() as i32;
        let document = json!({ "headline": address, "address": address });
        site.save(entry, "en", number, document).await;
        site.publish(entry, "development", number + 1).await;
    }
    site.release("production", &[], &[&one, &two]).await;
    for (address, entry) in [("one", &two), ("two", &one)] {
        let there = site
            .read(&key, &format!("/content/article/{address}"))
            .await;
        assert_eq!(there.body["id"], json!(entry), "{there:?}");
    }
    // Websites hear where each page was before.
    let old = "select count(*) from webhook_messages where body like '%\"old_slug\":\"one\"%' or body like '%\"old_slug\":\"two\"%'";
    assert_eq!(site.test.really(old).await, 2);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_app_releases_only_where_it_may() {
    let mut site = Site::fresh().await;
    let (article, entry) = (site.article.clone(), site.article("First").await);
    let app = json!({ "name": "Deploy", "permissions": ["content.read", "content.publish", "types.manage", "types.publish"], "environments": ["staging"] });
    let made = site.post("/apps", app).await;
    assert_eq!(made.status, 201, "{made:?}");
    let token = text(&made.body["token"]);
    let program = async |site: &Site, path: String, body: Value| {
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/v1{}{path}", site.base))
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        site.test.browser().send(request).await
    };
    let production = site.promotions("production").await;
    let staging = site.promotions("staging").await;
    let (types, both) = (chosen(&[&article], &[]), chosen(&[&article], &[&entry]));
    for body in [&types, &both] {
        let refused = program(&site, format!("{production}/check"), body.clone()).await;
        expect(&refused, 403, "permission_denied");
        let checked = program(&site, format!("{staging}/check"), body.clone()).await;
        assert_eq!(checked.body["problems"], json!([]), "{checked:?}");
    }
    let run = async |site: &mut Site, body: &Value| {
        let checked = program(site, format!("{staging}/check"), body.clone()).await;
        let mut start = body.clone();
        start["id"] = json!(uuid::Uuid::now_v7());
        start["seen"] = checked.body["seen"].clone();
        let started = program(site, staging.clone(), start).await;
        assert_eq!(started.status, 202, "{started:?}");
        text(&started.body["id"])
    };
    // It loses staging before the worker comes.
    let id = run(&mut site, &types).await;
    let path = format!("/apps/{}", text(&made.body["app"]["id"]));
    let less = |environments: Value| json!({ "name": "Deploy", "permissions": ["content.read", "content.publish", "types.manage", "types.publish"], "environments": environments });
    let changed = site
        .write("PATCH", &path, less(json!(["development"])))
        .await;
    assert_eq!(changed.status, 200, "{changed:?}");
    assert_eq!(
        site.ended(&id).await["problems"][0]["problem"],
        "permission_denied"
    );
    // Types alone need the right for the place too.
    for body in [&types, &both] {
        let refused = program(&site, format!("{staging}/check"), body.clone()).await;
        expect(&refused, 403, "permission_denied");
    }
    site.write("PATCH", &path, less(json!(["staging"]))).await;
    let id = run(&mut site, &both).await;
    let release = site.ended(&id).await;
    assert_eq!(release["state"], "finished", "{release}");
    assert_eq!(release["started_by"], "Deploy (app)");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_page_says_how_far_a_release_is() {
    let mut site = Site::new().await;
    let entry = site.article("First").await;
    let id = site.start("production", &[], &[&entry]).await;
    // It cannot get further than its last step while somebody holds the entry.
    let mut other = site.test.database.begin().await.unwrap();
    sqlx::query(
        "select set_config('rushwork.project', (select id::text from projects limit 1), true)",
    )
    .execute(&mut *other)
    .await
    .unwrap();
    sqlx::query("select 1 from entries for no key update")
        .execute(&mut *other)
        .await
        .unwrap();
    let mut owner = site.owner.clone();
    let path = format!("{}/releases/{id}", site.base);
    let (seen, ()) = tokio::join!(
        async {
            assert!(site.test.until_blocked().await);
            wait(50).await;
            let seen = owner.get(&path).await.body;
            other.commit().await.unwrap();
            seen
        },
        site.test.send_mail()
    );
    assert_eq!(
        json!([seen["state"], seen["done"], seen["entries"]]),
        json!(["running", 1, 1])
    );
    assert_eq!(site.ended(&id).await["state"], "finished");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_old_project_keeps_its_types_after_the_update() {
    use sqlx::Connection;
    let (name, owner_url) = Test::before(15).await;
    let mut owner = sqlx::PgConnection::connect(&owner_url).await.unwrap();
    let old = "
        do $$ declare name text; begin
            foreach name in array array['environments', 'content_types', 'content_fields'] loop
                execute format('alter table %I no force row level security', name);
            end loop;
        end $$;
        insert into projects (id, slug, name) values ('00000000-0000-0000-0000-000000000001', 'old', 'Old'), ('00000000-0000-0000-0000-000000000002', 'empty', 'Empty');
        insert into environments (project_id, id, kind)
            select p.id, gen_random_uuid(), kind from projects p, unnest(array['production', 'development', 'staging']) kind;
        insert into content_types (project_id, id, kind, key, name) values
            ('00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-00000000000a', 'collection', 'article', 'Article');
        insert into content_fields (project_id, id, type_id, key, name, shape, required, position, retired_at) values
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), '00000000-0000-0000-0000-00000000000a', 'old', 'Old', '{\"kind\":\"text\",\"longest\":null}', false, 2, now()),
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), '00000000-0000-0000-0000-00000000000a', 'headline', 'Headline', '{\"kind\":\"text\",\"longest\":80}', true, 1, null);
        do $$ declare name text; begin
            foreach name in array array['environments', 'content_types', 'content_fields'] loop
                execute format('alter table %I force row level security', name);
            end loop;
        end $$;";
    sqlx::raw_sql(old).execute(&mut owner).await.unwrap();
    rushwork::database::migrate(&owner_url.clone().into())
        .await
        .unwrap();
    let test = Test::on(name, owner_url, &[]).await;
    let copies = "select count(*) from environment_types t join environments e on e.id = t.environment_id where t.number = 1 and e.kind <> 'development'";
    assert_eq!(test.really(copies).await, 2);
    assert_eq!(
        test.really("select count(*) from environment_types").await,
        2
    );
    let open = "select count(*) from pg_class where relnamespace = 'public'::regnamespace and relrowsecurity and not relforcerowsecurity";
    assert_eq!(test.really(open).await, 0);

    // The server reads the copies as its own types: the fields in their order, and the retired ones too.
    let sql = "select t.types from environment_types t join environments e on e.id = t.environment_id where e.kind = 'production'";
    let mut owner = test.database.begin().await.unwrap();
    let old = "select set_config('rushwork.project', '00000000-0000-0000-0000-000000000001', true)";
    sqlx::query(old).execute(&mut *owner).await.unwrap();
    let types: Value = sqlx::query_scalar(sql)
        .fetch_one(&mut *owner)
        .await
        .unwrap();
    let types: Vec<rushwork::modules::content::dto::ContentType> =
        serde_json::from_value(types).unwrap();
    let fields: Vec<_> = types[0]
        .fields
        .iter()
        .map(|field| (field.key.as_str(), field.active(), field.required))
        .collect();
    assert_eq!(fields, [("headline", true, true), ("old", false, false)]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_never_reaches_into_another_project() {
    let mut site = Site::new().await;
    let entry = site.article("Secret").await;
    let release = site.release("production", &[], &[&entry]).await;
    let there = site.promotions("production").await;
    let article = site.article.clone();
    let (own, other) = (site.base.clone(), site.owner.project("Other site").await);
    let base = format!("/projects/{other}");
    let mut owner = site.owner.clone();
    let production = owner.environment(&base, "production").await;
    let path = format!("{base}/environments/{production}/promotions");

    // The same person belongs to both projects. The address still decides which one is asked.
    let entries = owner
        .post(&format!("{path}/check"), chosen(&[], &[&entry]))
        .await;
    assert_eq!(problems(&entries.body), ["not_published - -"]);
    assert_eq!(entries.body["seen"], Value::Null);
    let types = owner
        .post(&format!("{path}/check"), chosen(&[&article], &[]))
        .await;
    expect(&types, 422, "invalid_fields");
    let id = text(&release["id"]);
    let found = owner.get(&format!("{base}/releases/{id}")).await;
    expect(&found, 404, "not_found");
    let found = owner.get(&format!("{base}{there}?from=development")).await;
    expect(&found, 404, "not_found");
    // An ID that another project has used says nothing about it either.
    let mut again = start(&[], &[&entry], &json!(""));
    again["id"] = json!(id);
    expect(&owner.post(&path, again).await, 409, "changed_meanwhile");
    assert_eq!(owner.get(&format!("{own}/releases/{id}")).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_old_release_says_what_it_did_until_the_project_is_erased() {
    let mut site = Site::new().await;
    let notice = site.add_type("collection", "notice").await;
    let entry = site.article("First").await;
    let id = text(&site.release("production", &[&notice], &[&entry]).await["id"]);
    // Both go away later.
    let type_path = format!("/types/{notice}");
    let gone = site.write("DELETE", &type_path, json!({})).await;
    assert!(gone.status.is_success(), "{gone:?}");
    let path = format!("/entries/{entry}");
    for environment in ["production", "development"] {
        let place = json!({ "environment": environment, "language": "en" });
        site.post(&format!("{path}/unpublish"), place).await;
    }
    assert_eq!(site.write("DELETE", &path, json!({})).await.status, 200);
    let release = site.get(&format!("/releases/{id}")).await.body;
    assert_eq!(release["moved_types"][0]["name"], "notice", "{release}");
    assert_eq!(release["moved_entries"][0]["title"], "First");
    let list = site.get("/releases").await.body;
    assert_eq!(list["releases"].as_array().unwrap().len(), 2);
    let older = site.get("/releases?before=2").await.body;
    assert_eq!(older["releases"][0]["number"], 1);

    let draft = "insert into type_drafts (project_id, type_id, definition, based_on) select project_id, id, '{}', version from content_types returning 1";
    assert_eq!(site.test.as_owner(draft).await.len(), 1);
    assert!(site.test.really("select count(*) from type_versions").await > 0);
    let name = json!({ "name": "Example site" });
    let deleted = site.write("DELETE", "", name).await;
    assert_eq!(deleted.status, 200, "{deleted:?}");
    let due = "update projects set erase_at = now() - interval '1 second' returning 1";
    site.test.as_owner(due).await;
    let run = "update outbox_jobs set run_at = now() where kind = 'erase_project' returning 1";
    site.test.as_owner(run).await;
    site.test.send_mail().await;
    let left = "select (select count(*) from projects) + (select count(*) from releases) + (select count(*) from release_items) + (select count(*) from environment_types) + (select count(*) from type_versions) + (select count(*) from type_drafts)";
    assert_eq!(site.test.really(left).await, 0);
}
