//! Types, fields, languages, entries and their versions.
//! Run with: cargo test --test content -- --ignored

mod common;

use common::{Answer, Browser, Test};
use serde_json::{Value, json};

struct Site {
    test: Test,
    owner: Browser,
    base: String,
}

impl Site {
    /// A project with articles that have a headline, an address, a price, related articles and blocks.
    async fn new() -> Self {
        let (test, mut owner) = Test::with_owner().await;
        let project = owner.project("Example site").await;
        let mut site = Self {
            test,
            owner,
            base: format!("/projects/{project}"),
        };
        let quote = site.add_type("component", "quote").await;
        site.field(&quote, "text", json!({ "kind": "text" }), json!({}))
            .await;
        let article = site.add_type("collection", "article").await;
        let own = json!({ "localized": true });
        for (key, shape, more) in [
            ("headline", json!({ "kind": "text" }), &own),
            ("address", json!({ "kind": "slug" }), &own),
            ("price", json!({ "kind": "number" }), &json!({})),
            (
                "related",
                json!({ "kind": "reference", "types": ["article"], "many": true }),
                &json!({}),
            ),
            (
                "sections",
                json!({ "kind": "blocks", "components": ["quote"] }),
                &own,
            ),
        ] {
            site.field(&article, key, shape, more.clone()).await;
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

    async fn add_type(&mut self, kind: &str, key: &str) -> String {
        let answer = self
            .post("/types", json!({ "kind": kind, "key": key, "name": key }))
            .await;
        assert_eq!(answer.status, 201, "{answer:?}");
        id(&answer)
    }

    async fn try_field(&mut self, of: &str, key: &str, shape: Value, more: Value) -> Answer {
        let mut body = json!({ "key": key, "name": key, "shape": shape });
        body.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        self.post(&format!("/types/{of}/fields"), body).await
    }

    /// Returns the ID of the new field.
    async fn field(&mut self, of: &str, key: &str, shape: Value, more: Value) -> String {
        let answer = self.try_field(of, key, shape, more).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        let fields = answer.body["fields"].as_array().unwrap();
        fields.last().unwrap()["id"].as_str().unwrap().to_owned()
    }

    async fn article(&mut self, document: Value) -> Answer {
        self.post(
            "/entries",
            json!({ "type": "article", "document": document }),
        )
        .await
    }

    async fn save(&mut self, entry: &str, language: &str, number: i32, document: Value) -> Answer {
        self.post(
            &format!("/entries/{entry}/document"),
            json!({ "language": language, "number": number, "document": document }),
        )
        .await
    }

    async fn titles(&mut self, query: &str) -> Vec<String> {
        let answer = self.get(&format!("/entries?{query}")).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        let entries = answer.body["entries"].as_array().unwrap();
        entries
            .iter()
            .map(|entry| entry["title"].as_str().unwrap_or("-").to_owned())
            .collect()
    }

    async fn type_id(&mut self, key: &str) -> String {
        let types = self.get("/types").await.body;
        let types = types["types"].as_array().unwrap();
        let found = types.iter().find(|found| found["key"] == key).unwrap();
        found["id"].as_str().unwrap().to_owned()
    }
}

fn id(answer: &Answer) -> String {
    answer.body["id"].as_str().unwrap().to_owned()
}

fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

/// The problems of a refused document.
fn problems(answer: &Answer) -> Vec<(String, String)> {
    expect(answer, 422, "invalid_content");
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let found = answer.body["error"]["problems"].as_array().unwrap();
    found
        .iter()
        .map(|found| (text(&found["path"]), text(&found["problem"])))
        .collect()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn types_and_fields_follow_their_rules() {
    let mut site = Site::new().await;
    let article = site.type_id("article").await;
    let quote = site.type_id("quote").await;

    let again = site
        .post(
            "/types",
            json!({ "kind": "single", "key": "article", "name": "x" }),
        )
        .await;
    assert_eq!(again.body["error"]["fields"]["key"], "taken");
    let wrong = site
        .post(
            "/types",
            json!({ "kind": "single", "key": "My Type", "name": "" }),
        )
        .await;
    assert_eq!(wrong.body["error"]["fields"]["key"], "invalid_key");
    assert_eq!(wrong.body["error"]["fields"]["name"], "required");

    let text = json!({ "kind": "text" });
    for (of, key, shape, field, problem) in [
        (&article, "headline", text.clone(), "key", "taken"),
        (
            &article,
            "second",
            json!({ "kind": "slug" }),
            "shape",
            "one_slug",
        ),
        (
            &quote,
            "address",
            json!({ "kind": "slug" }),
            "shape",
            "one_slug",
        ),
        (
            &article,
            "x",
            json!({ "kind": "component", "component": "article" }),
            "shape",
            "unknown_type",
        ),
        (
            &article,
            "x",
            json!({ "kind": "reference", "types": ["quote"] }),
            "shape",
            "unknown_type",
        ),
        (
            &quote,
            "x",
            json!({ "kind": "component", "component": "quote" }),
            "shape",
            "contains_itself",
        ),
        (
            &article,
            "x",
            json!({ "kind": "choice", "options": [] }),
            "shape",
            "options_required",
        ),
    ] {
        let answer = site.try_field(of, key, shape, json!({})).await;
        assert_eq!(answer.body["error"]["fields"][field], problem, "{answer:?}");
    }
    let unknown = site
        .try_field(
            &article,
            "x",
            json!({ "kind": "text", "color": "red" }),
            json!({}),
        )
        .await;
    assert_eq!(unknown.status, 422);

    // A field in use by another type protects the component.
    let kept = site
        .write("DELETE", &format!("/types/{quote}"), json!({}))
        .await;
    expect(&kept, 409, "in_use");

    let types = site.get("/types").await.body;
    let fields = types["types"][0]["fields"].as_array().unwrap().clone();
    let price = fields[2]["id"].as_str().unwrap().to_owned();
    let other = site
        .write(
            "PATCH",
            &format!("/fields/{price}"),
            json!({ "name": "Price", "shape": text }),
        )
        .await;
    assert_eq!(other.body["error"]["fields"]["shape"], "other_kind");
    let entry = site.article(json!({ "price": 3 })).await;
    assert_eq!(entry.status, 201, "{entry:?}");
    let moved = site
        .write(
            "PATCH",
            &format!("/fields/{price}"),
            json!({ "name": "Price", "shape": { "kind": "number" }, "localized": true }),
        )
        .await;
    assert_eq!(moved.body["error"]["fields"]["localized"], "has_entries");
    let named = site
        .write(
            "PATCH",
            &format!("/fields/{price}"),
            json!({ "name": "Price in euros", "shape": { "kind": "number", "whole": true } }),
        )
        .await;
    assert_eq!(named.body["fields"][2]["name"], "Price in euros");
    assert_eq!(named.body["fields"][2]["key"], "price");

    let mut order: Vec<Value> = fields.iter().map(|field| field["id"].clone()).collect();
    order.reverse();
    let ordered = site
        .post(
            &format!("/types/{article}/order"),
            json!({ "fields": order }),
        )
        .await;
    assert_eq!(ordered.body["fields"][0]["key"], "sections");
    order.pop();
    let short = site
        .post(
            &format!("/types/{article}/order"),
            json!({ "fields": order }),
        )
        .await;
    expect(&short, 409, "changed_meanwhile");

    let used = site
        .write("DELETE", &format!("/types/{article}"), json!({}))
        .await;
    expect(&used, 409, "has_entries");
    // A deleted entry can come back, so it counts as well.
    let page = site.add_type("collection", "page").await;
    let entry = site
        .post("/entries", json!({ "type": "page", "document": {} }))
        .await;
    site.write("DELETE", &format!("/entries/{}", id(&entry)), json!({}))
        .await;
    let kept = site
        .write("DELETE", &format!("/types/{page}"), json!({}))
        .await;
    expect(&kept, 409, "has_entries");
    let empty = site.add_type("collection", "empty").await;
    let gone = site
        .write("DELETE", &format!("/types/{empty}"), json!({}))
        .await;
    assert_eq!(gone.status, 204);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn retired_values_come_back() {
    let mut site = Site::new().await;
    let types = site.get("/types").await.body;
    let price = types["types"][0]["fields"][2]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let entry = id(&site.article(json!({ "headline": "One", "price": 3 })).await);
    let article = site.type_id("article").await;

    let retired = site
        .post(&format!("/fields/{price}/retire"), json!({}))
        .await;
    assert!(retired.body["fields"][2]["retired_at"].is_string());
    let again = site
        .try_field(&article, "price", json!({ "kind": "text" }), json!({}))
        .await;
    assert_eq!(again.body["error"]["fields"]["key"], "retired");
    // An editor that keeps what it got loses nothing.
    let document = site
        .get(&format!("/entries/{entry}/document?language=en"))
        .await;
    assert_eq!(document.body["document"]["price"], 3);
    let mut document = document.body["document"].clone();
    document["headline"] = json!("Two");
    assert_eq!(site.save(&entry, "en", 1, document).await.status, 200);
    let back = site
        .post(&format!("/fields/{price}/restore"), json!({}))
        .await;
    assert!(back.body["fields"][2]["retired_at"].is_null());
    let document = site
        .get(&format!("/entries/{entry}/document?language=en"))
        .await;
    assert_eq!(
        document.body["document"],
        json!({ "headline": "Two", "price": 3 })
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn every_save_is_a_version_and_none_is_lost() {
    let mut site = Site::new().await;
    let entry = id(&site.article(json!({ "headline": "One" })).await);
    let two = site
        .save(&entry, "en", 1, json!({ "headline": "Two" }))
        .await;
    assert_eq!(two.body["number"], 2);
    // The same person double-clicks. That is no conflict and no new version.
    let same = site
        .save(&entry, "en", 1, json!({ "headline": " Two " }))
        .await;
    assert_eq!(
        (same.status.as_u16(), &same.body["number"]),
        (200, &json!(2))
    );
    // Someone else still has version 1 open.
    let late = site
        .save(&entry, "en", 1, json!({ "headline": "Three" }))
        .await;
    expect(&late, 409, "changed_meanwhile");

    let first = site
        .get(&format!("/entries/{entry}/document?language=en&number=1"))
        .await;
    assert_eq!(first.body["document"]["headline"], "One");
    let missing = site
        .get(&format!("/entries/{entry}/document?language=en&number=9"))
        .await;
    expect(&missing, 404, "not_found");
    let versions = site
        .get(&format!("/entries/{entry}/versions?language=en"))
        .await;
    let numbers: Vec<_> = versions.body["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|version| version["number"].as_i64().unwrap())
        .collect();
    assert_eq!(numbers, [2, 1]);

    // Two people save at the same moment. Exactly one of them wins.
    let (mut a, mut b) = (site.owner.clone(), site.owner.clone());
    let path = format!("{}/entries/{entry}/document", site.base);
    let body =
        |text: &str| json!({ "language": "en", "number": 2, "document": { "headline": text } });
    let (first, second) = tokio::join!(a.post(&path, body("A")), b.post(&path, body("B")));
    let mut results = [first.status.as_u16(), second.status.as_u16()];
    results.sort_unstable();
    assert_eq!(results, [200, 409], "{first:?} {second:?}");

    // No role of the server may change or remove a version.
    for sql in [
        "update entry_versions set document = '{}'",
        "delete from entry_versions",
    ] {
        let refused = sqlx::query(sql)
            .execute(&site.test.database)
            .await
            .unwrap_err();
        let code = refused.as_database_error().unwrap().code().unwrap();
        assert_eq!(code, "42501", "{sql}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_language_holds_its_own_values_only() {
    let mut site = Site::new().await;
    let wrong = site.post("/languages", json!({ "code": "german" })).await;
    assert_eq!(wrong.body["error"]["fields"]["code"], "invalid_language");
    let added = site.post("/languages", json!({ "code": "de-ch" })).await;
    assert_eq!(added.status, 201);
    assert_eq!(added.body["languages"][1]["code"], "de-CH");
    let entry = id(&site
        .article(json!({ "headline": "One", "address": "one", "price": 3 }))
        .await);

    let empty = site
        .get(&format!("/entries/{entry}/document?language=de-CH"))
        .await;
    assert_eq!(empty.body["number"], 0);
    // The same address is fine in another language. What counts for all of them stays with the main one.
    let saved = site
        .save(
            &entry,
            "de-CH",
            0,
            json!({ "headline": "Eins", "address": "one", "price": 4 }),
        )
        .await;
    assert_eq!(saved.status, 200, "{saved:?}");
    let own = site
        .get(&format!("/entries/{entry}/document?language=de-CH"))
        .await;
    assert_eq!(
        own.body["document"],
        json!({ "headline": "Eins", "address": "one" })
    );
    let unknown = site.save(&entry, "fr", 0, json!({})).await;
    assert_eq!(unknown.body["error"]["fields"]["language"], "unknown");
    let read = site.get(&format!("/entries/{entry}")).await;
    assert_eq!(read.body["languages"], json!(["de-CH", "en"]));
    assert_eq!(read.body["title"], "One", "the main language names it");

    let used = site.write("DELETE", "/languages/de-CH", json!({})).await;
    expect(&used, 409, "has_entries");
    let main = site.write("DELETE", "/languages/en", json!({})).await;
    expect(&main, 409, "main_language");
    let late = site
        .post("/languages", json!({ "code": "fr", "main": true }))
        .await;
    expect(&late, 409, "has_entries");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_main_language_changes_only_while_nothing_is_written() {
    let mut site = Site::new().await;
    site.post("/languages", json!({ "code": "fr" })).await;
    let main = site
        .post("/languages", json!({ "code": "fr", "main": true }))
        .await;
    assert_eq!(main.status, 201, "{main:?}");
    assert_eq!(
        main.body["languages"],
        json!([{ "code": "fr", "main": true, "entries": 0 }])
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_address_belongs_to_one_entry() {
    let mut site = Site::new().await;
    let first = id(&site.article(json!({ "address": "about" })).await);
    let second = site.article(json!({ "address": "about" })).await;
    assert_eq!(
        problems(&second),
        [("address".to_owned(), "taken".to_owned())]
    );
    let count = site.titles("type=article").await.len();
    assert_eq!(count, 1, "a refused entry leaves nothing behind");

    site.write("DELETE", &format!("/entries/{first}"), json!({}))
        .await;
    let second = site.article(json!({ "address": "about" })).await;
    assert_eq!(second.status, 201);
    // The first one returns, but its address stays with the entry that uses it now.
    let back = site
        .post(&format!("/entries/{first}/restore"), json!({}))
        .await;
    assert_eq!(back.status, 200);
    let stuck = site
        .save(&first, "en", 1, json!({ "address": "about", "price": 1 }))
        .await;
    assert_eq!(
        problems(&stuck),
        [("address".to_owned(), "taken".to_owned())]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn nothing_in_use_is_deleted() {
    let mut site = Site::new().await;
    let target = id(&site.article(json!({ "headline": "Target" })).await);
    let source = id(&site
        .article(json!({ "headline": "Source", "related": [target] }))
        .await);
    let used = site
        .write("DELETE", &format!("/entries/{target}"), json!({}))
        .await;
    expect(&used, 409, "in_use");
    let uses = site.get(&format!("/entries/{target}/uses")).await;
    assert_eq!(uses.body["entries"][0]["id"], source.as_str());

    let quote = site.type_id("quote").await;
    for wrong in [
        json!(["00000000-0000-0000-0000-000000000000"]),
        json!([quote]),
        json!(["../x"]),
    ] {
        let answer = site.article(json!({ "related": wrong })).await;
        assert_eq!(
            problems(&answer),
            [("related".to_owned(), "unknown_entry".to_owned())]
        );
    }

    let deleted = site
        .write("DELETE", &format!("/entries/{source}"), json!({}))
        .await;
    assert!(deleted.body["erase_at"].is_string(), "{deleted:?}");
    assert_eq!(site.titles("").await, ["Target"]);
    assert_eq!(site.titles("deleted=true").await, ["Source"]);
    let free = site
        .write("DELETE", &format!("/entries/{target}"), json!({}))
        .await;
    assert_eq!(free.status, 200, "a deleted entry holds nothing back");
    let save = site.save(&target, "en", 1, json!({})).await;
    expect(&save, 409, "entry_deleted");

    // The job comes due early, then on time.
    let due = "update outbox_jobs set run_at = now(), done_at = null, payload = pairs.payload from (
            select jobs.id, jsonb_build_object('project', entry.project_id, 'entry', entry.id) as payload
            from (select id, row_number() over (order by id) as place from outbox_jobs where kind = 'erase_entry') jobs
            join (select *, row_number() over (order by id) as place from entries) entry using (place)
        ) pairs where outbox_jobs.id = pairs.id returning 1";
    site.test.as_owner(due).await;
    site.test.send_mail().await;
    let left = "select count(*) from entries";
    assert_eq!(site.test.really(left).await, 2);
    site.test
        .as_owner("update entries set erase_at = now() - interval '1 second' returning 1")
        .await;
    site.test.as_owner(due).await;
    site.test.send_mail().await;
    for table in [
        left,
        "select count(*) from entry_versions",
        "select count(*) from entry_languages",
    ] {
        assert_eq!(site.test.really(table).await, 0, "{table}");
    }
    let erased = "select count(*) from audit_events where action = 'entry.erased'";
    assert_eq!(site.test.count(erased).await, 2);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn lists_filter_search_and_turn_pages() {
    let mut site = Site::new().await;
    let settings = site.add_type("single", "settings").await;
    site.field(&settings, "name", json!({ "kind": "text" }), json!({}))
        .await;
    for number in 0..52 {
        let made = site
            .article(json!({ "headline": format!("Story {number}") }))
            .await;
        assert_eq!(made.status, 201);
    }
    let one = json!({ "type": "settings", "document": { "name": "100% ours" } });
    assert_eq!(site.post("/entries", one.clone()).await.status, 201);
    expect(&site.post("/entries", one).await, 409, "already_exists");
    let part = site
        .post("/entries", json!({ "type": "quote", "document": {} }))
        .await;
    assert_eq!(part.body["error"]["fields"]["type"], "unknown");

    assert_eq!(site.titles("type=settings").await, ["100% ours"]);
    assert_eq!(site.titles("q=STORY%2051").await, ["Story 51"]);
    assert_eq!(
        site.titles("q=%25").await,
        ["100% ours"],
        "% is no wildcard"
    );
    let first = site.get("/entries?type=article").await;
    assert_eq!(first.body["more"], true);
    let entries = first.body["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 50);
    let last = entries[49]["id"].as_str().unwrap().to_owned();
    let rest = site.titles(&format!("type=article&after={last}")).await;
    assert_eq!(rest, ["Story 1", "Story 0"]);
    assert_eq!(site.titles(&format!("ids={last}")).await, ["Story 2"]);
    expect(&site.get("/entries?ids=x").await, 400, "bad_request");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn large_documents_fit_and_larger_ones_do_not() {
    let mut site = Site::new().await;
    let article = site.type_id("article").await;
    site.field(&article, "body", json!({ "kind": "rich_text" }), json!({}))
        .await;
    let text = |size: usize| {
        let line = json!({ "type": "paragraph", "content": [{ "type": "text", "text": "a".repeat(size) }] });
        json!({ "body": { "type": "doc", "content": [line] } })
    };
    assert_eq!(site.article(text(400_000)).await.status, 201);
    expect(&site.article(text(600_000)).await, 413, "too_large");
    let elsewhere = site
        .post(
            "/types",
            json!({ "kind": "single", "key": "x", "name": "a".repeat(100_000) }),
        )
        .await;
    expect(&elsewhere, 413, "too_large");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn each_permission_opens_only_its_part() {
    let mut site = Site::new().await;
    let entry = id(&site.article(json!({ "headline": "One" })).await);
    let role = site
        .post(
            "/roles",
            json!({ "name": "Reader", "description": "", "permissions": ["project.read", "content.read"] }),
        )
        .await;
    assert_eq!(role.status, 201, "{role:?}");
    let mut reader = site.test.member("reader@example.com").await;
    site.post(
        "/invitations",
        json!({ "email": "reader@example.com", "role_id": role.body["id"] }),
    )
    .await;
    let token = site.test.token().await;
    reader
        .post("/invitations/accept", json!({ "token": token }))
        .await;

    let base = site.base.clone();
    for path in [
        "types".to_owned(),
        "languages".to_owned(),
        "entries".to_owned(),
        format!("entries/{entry}/document?language=en"),
    ] {
        let answer = reader.get(&format!("{base}/{path}")).await;
        assert_eq!(answer.status, 200, "{path} {answer:?}");
    }
    for (method, path, body) in [
        ("POST", "languages".to_owned(), json!({ "code": "de" })),
        (
            "POST",
            "types".to_owned(),
            json!({ "kind": "single", "key": "x", "name": "x" }),
        ),
        (
            "POST",
            "entries".to_owned(),
            json!({ "type": "article", "document": {} }),
        ),
        (
            "POST",
            format!("entries/{entry}/document"),
            json!({ "language": "en", "number": 1, "document": {} }),
        ),
        ("DELETE", format!("entries/{entry}"), json!({})),
        ("POST", format!("entries/{entry}/restore"), json!({})),
    ] {
        let answer = reader.write(method, &format!("{base}/{path}"), body).await;
        expect(&answer, 403, "permission_denied");
    }

    // An archived project can be read, and nothing in it changes.
    site.post("/archive", json!({})).await;
    let late = site.save(&entry, "en", 1, json!({})).await;
    expect(&late, 409, "project_archived");
    assert_eq!(site.get("/entries").await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn content_of_another_project_is_not_found() {
    let mut site = Site::new().await;
    let entry = id(&site.article(json!({ "headline": "One" })).await);
    let article = site.type_id("article").await;
    let field = site.get("/types").await.body["types"][0]["fields"][0]["id"].clone();
    let field = field.as_str().unwrap();
    let other = site.owner.project("Other").await;
    let base = format!("/projects/{other}");
    let shape = json!({ "kind": "text" });
    for (method, path, body) in [
        ("GET", format!("entries/{entry}"), json!({})),
        ("GET", format!("entries/{entry}/uses"), json!({})),
        (
            "GET",
            format!("entries/{entry}/document?language=en"),
            json!({}),
        ),
        (
            "GET",
            format!("entries/{entry}/versions?language=en"),
            json!({}),
        ),
        ("DELETE", format!("entries/{entry}"), json!({})),
        ("POST", format!("entries/{entry}/restore"), json!({})),
        (
            "POST",
            format!("entries/{entry}/document"),
            json!({ "language": "en", "number": 1, "document": {} }),
        ),
        ("PATCH", format!("types/{article}"), json!({ "name": "x" })),
        ("DELETE", format!("types/{article}"), json!({})),
        (
            "POST",
            format!("types/{article}/fields"),
            json!({ "key": "x", "name": "x", "shape": shape }),
        ),
        (
            "POST",
            format!("types/{article}/order"),
            json!({ "fields": [] }),
        ),
        (
            "PATCH",
            format!("fields/{field}"),
            json!({ "name": "x", "shape": shape }),
        ),
        ("POST", format!("fields/{field}/retire"), json!({})),
        ("POST", format!("fields/{field}/restore"), json!({})),
        ("DELETE", "languages/de".to_owned(), json!({})),
    ] {
        let path = format!("{base}/{path}");
        let answer = if method == "GET" {
            site.owner.get(&path).await
        } else {
            site.owner.write(method, &path, body).await
        };
        assert_eq!(answer.status, 404, "{method} {path} {answer:?}");
    }
    // A type with the same name there cannot point to an entry from here.
    site.base = base;
    let page = site.add_type("collection", "article").await;
    site.field(
        &page,
        "related",
        json!({ "kind": "reference", "types": ["article"] }),
        json!({}),
    )
    .await;
    let answer = site.article(json!({ "related": entry })).await;
    assert_eq!(
        problems(&answer),
        [("related".to_owned(), "unknown_entry".to_owned())]
    );
    assert!(site.titles("").await.is_empty());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_entries_can_link_to_each_other_at_once() {
    let mut site = Site::new().await;
    let one = id(&site.article(json!({ "headline": "One" })).await);
    let two = id(&site.article(json!({ "headline": "Two" })).await);
    let mut other = site.owner.clone();
    for number in 1..=15 {
        let link = |target: &str| json!({ "language": "en", "number": number, "document": { "headline": format!("Round {number}"), "related": [target] } });
        let path = |entry: &str| format!("{}/entries/{entry}/document", site.base);
        let (first, second) = (path(&one), path(&two));
        let (first, second) = tokio::join!(
            site.owner.post(&first, link(&two)),
            other.post(&second, link(&one))
        );
        assert_eq!(first.status, 200, "round {number}: {first:?}");
        assert_eq!(second.status, 200, "round {number}: {second:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn nothing_links_to_an_entry_that_is_being_deleted() {
    let mut site = Site::new().await;
    let target = id(&site.article(json!({ "headline": "Target" })).await);
    let source = id(&site.article(json!({ "headline": "Source" })).await);

    // Another request has just deleted it, and has not committed yet.
    let mut deletion = site.test.database.begin().await.unwrap();
    for sql in [
        "select set_config('rushwork.project', (select id::text from projects), true)",
        "select 1 from entries where id = (select entry_id from entry_languages where title = 'Target') for update",
        "update entries set deleted_at = now(), erase_at = now() + interval '30 days'
         where id = (select entry_id from entry_languages where title = 'Target')",
    ] {
        sqlx::query(sql).execute(&mut *deletion).await.unwrap();
    }
    let mut owner = site.owner.clone();
    let path = format!("{}/entries/{source}/document", site.base);
    let link = json!({ "language": "en", "number": 1, "document": { "headline": "Source", "related": [target] } });
    let save = tokio::spawn(async move { owner.post(&path, link).await });
    assert!(site.test.until_blocked().await);
    deletion.commit().await.unwrap();
    assert_eq!(
        problems(&save.await.unwrap()),
        [("related".to_owned(), "unknown_entry".to_owned())]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn each_change_of_a_type_is_kept_and_none_can_be_altered() {
    let mut site = Site::new().await;
    let note = site.add_type("collection", "note").await;
    let versions = "select count(*) from type_versions v join content_types t on t.id = v.type_id where t.key = 'note'";
    assert_eq!(site.test.really(versions).await, 0);
    let text = json!({ "kind": "text" });
    let first = site.field(&note, "first", text.clone(), json!({})).await;
    let second = site.field(&note, "second", text.clone(), json!({})).await;
    let path = format!("/fields/{first}");
    let named = json!({ "name": "Better", "shape": text });
    // The second time nothing is different.
    for _ in 0..2 {
        let changed = site.write("PATCH", &path, named.clone()).await;
        assert_eq!(changed.status, 200, "{changed:?}");
    }
    assert_eq!(site.test.really(versions).await, 3);
    for _ in 0..2 {
        site.post(&format!("{path}/retire"), json!({})).await;
    }
    site.post(&format!("{path}/restore"), json!({})).await;
    let order = json!({ "fields": [second, first] });
    let ordered = site.post(&format!("/types/{note}/order"), order).await;
    assert_eq!(ordered.status, 200, "{ordered:?}");
    assert_eq!(site.test.really(versions).await, 6);
    let newest = "select count(*) from type_versions v join content_types t on t.id = v.type_id and t.version = v.number
        where t.key = 'note' and v.number = 6 and v.definition #>> '{fields,0,key}' = 'second' and v.published_by = t.changed_by
        and v.hash = sha256(convert_to(v.definition::text, 'UTF8'))";
    assert_eq!(site.test.really(newest).await, 1);

    // No answer says where a value is stored, and nobody can choose it.
    let all = site.get("/types").await;
    assert!(!all.body.to_string().contains("slot"));
    for name in ["slot", "earlier", "version"] {
        let body = json!({ "key": "third", "name": "Third", "shape": text, name: "first" });
        let refused = site.post(&format!("/types/{note}/fields"), body).await;
        assert!(refused.status.is_client_error(), "{name} {refused:?}");
    }

    // Two hundred stay, and the server cannot delete one of those.
    site.test
        .as_owner(
            "with old as (select v.* from type_versions v join content_types t on t.id = v.type_id where t.key = 'note' and v.number = 6),
             more as (insert into type_versions (project_id, type_id, number, definition, hash)
                 select project_id, type_id, number, definition, hash from (select project_id, type_id, definition, hash from old) o, generate_series(7, 250) number)
             update content_types set version = 250 where key = 'note' returning 1",
        )
        .await;
    site.post(&format!("{path}/retire"), json!({})).await;
    let kept = "select count(*) from type_versions v join content_types t on t.id = v.type_id where t.key = 'note' and v.number between 52 and 251";
    assert_eq!(site.test.really(kept).await, 200);
    assert_eq!(site.test.really(versions).await, 200);

    // Another project sees none of it, and can add nothing to it.
    let other = site.owner.project("Other site").await;
    site.test
        .as_owner("insert into type_drafts (project_id, type_id, definition, based_on) select project_id, id, '{}', 1 from content_types returning 1")
        .await;
    let theirs = site
        .test
        .as_owner("select project_id::text from content_types where key = 'note'");
    let theirs: String = sqlx::Row::get(&theirs.await[0], 0);
    let mut db = site.test.database.begin().await.unwrap();
    sqlx::query("select set_config('rushwork.project', (select id::text from projects where slug = $1), true)")
        .bind(other)
        .execute(&mut *db)
        .await
        .unwrap();
    for sql in [
        "select 1 from type_versions",
        "select 1 from type_drafts",
        "update type_drafts set revision = 9",
        "delete from type_drafts",
        "delete from type_versions",
    ] {
        let done = sqlx::query(sql).execute(&mut *db).await.unwrap();
        assert_eq!(done.rows_affected(), 0, "{sql}");
    }
    let foreign = sqlx::query("insert into type_versions (project_id, type_id, number, definition, hash) values ($1, $2, 900, '{}', sha256(''))")
        .bind(uuid::Uuid::parse_str(&theirs).unwrap())
        .bind(uuid::Uuid::parse_str(&note).unwrap())
        .execute(&mut *db)
        .await;
    let altered = sqlx::query("update type_versions set definition = '{}'")
        .execute(&site.test.database)
        .await;
    for refused in [foreign, altered] {
        let error = refused.unwrap_err();
        assert_eq!(error.as_database_error().unwrap().code().unwrap(), "42501");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn names_of_javascript_are_refused() {
    let mut site = Site::new().await;
    let article = site.type_id("article").await;
    let text = json!({ "kind": "text" });
    for key in ["__proto__", "constructor", "prototype"] {
        let field = site.try_field(&article, key, text.clone(), json!({})).await;
        assert_eq!(field.body["error"]["fields"]["key"], "invalid_key", "{key}");
        let body = json!({ "kind": "collection", "key": key, "name": "x" });
        let of = site.post("/types", body).await;
        assert_eq!(of.body["error"]["fields"]["key"], "invalid_key", "{key}");
    }
    // `types/new` is a page of the Studio.
    let body = json!({ "kind": "collection", "key": "new", "name": "New" });
    let of = site.post("/types", body).await;
    assert_eq!(of.body["error"]["fields"]["key"], "invalid_key");
    site.field(&article, "new", text, json!({})).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn settings_have_to_fit_their_field() {
    let mut site = Site::new().await;
    let article = site.type_id("article").await;
    let (text, number, tick) = (
        json!({ "kind": "text", "shortest": 3 }),
        json!({ "kind": "number" }),
        json!({ "kind": "yes_no" }),
    );
    let link = json!({ "kind": "reference", "types": ["article"] });
    let on_sale = json!({ "field": "on_sale", "is": true });
    for (shape, settings, problem) in [
        (&text, json!({ "default": "ab" }), ("default", "too_short")),
        (
            &number,
            json!({ "default": "5" }),
            ("default", "wrong_kind"),
        ),
        (
            &link,
            json!({ "default": "x" }),
            ("default", "not_possible"),
        ),
        (&tick, json!({ "unit": "kg" }), ("unit", "not_possible")),
        (
            &tick,
            json!({ "placeholder": "x" }),
            ("placeholder", "not_possible"),
        ),
        (
            &number,
            json!({ "unit": "a".repeat(21) }),
            ("unit", "too_long"),
        ),
        (
            &text,
            json!({ "visible_when": on_sale }),
            ("visible_when", "unknown_field"),
        ),
        (
            &text,
            json!({ "visible_when": { "field": "price", "is": true } }),
            ("visible_when", "not_possible"),
        ),
        (
            &text,
            json!({ "visible_when": { "field": "x", "is": true } }),
            ("visible_when", "not_possible"),
        ),
    ] {
        let answer = site
            .try_field(
                &article,
                "x",
                shape.clone(),
                json!({ "settings": settings }),
            )
            .await;
        assert_eq!(
            answer.body["error"]["fields"][problem.0], problem.1,
            "{answer:?}"
        );
    }
    for wrong in [
        json!({ "settings": { "color": "red" } }),
        json!({ "settings": { "width": "third" } }),
        json!({ "settings": { "visible_when": { "field": "price", "is": true, "run": "x" } } }),
        json!({ "slot": "price" }),
        json!({ "earlier": [] }),
    ] {
        let answer = site.try_field(&article, "x", text.clone(), wrong).await;
        assert_eq!(answer.status, 422, "{answer:?}");
    }
    for shape in [
        json!({ "kind": "text", "shortest": 9, "longest": 3 }),
        json!({ "kind": "choice", "options": [{ "key": "a", "name": "A" }], "fewest": 1 }),
        json!({ "kind": "decimal", "places": 7 }),
        json!({ "kind": "decimal", "places": 2, "least": "1.234" }),
        json!({ "kind": "rich_text", "largest_heading": 1 }),
    ] {
        let answer = site.try_field(&article, "x", shape, json!({})).await;
        assert_eq!(
            answer.body["error"]["fields"]["shape"], "invalid_limit",
            "{answer:?}"
        );
    }
    let pattern = json!({ "kind": "text", "pattern": { "matches": "(a", "help": "x" } });
    let answer = site.try_field(&article, "x", pattern, json!({})).await;
    assert_eq!(answer.body["error"]["fields"]["shape"], "invalid_pattern");

    let sale = site
        .field(
            &article,
            "on_sale",
            tick,
            json!({ "settings": { "default": false } }),
        )
        .await;
    let shown = json!({ "settings": { "visible_when": on_sale, "section": " Price ", "width": "half", "unit": "" } });
    let more = site.field(&article, "sale_price", number, shown).await;
    let types = site.get("/types").await.body;
    let fields = types["types"][0]["fields"].as_array().unwrap();
    assert_eq!(
        fields.last().unwrap()["settings"],
        json!({ "section": "Price", "width": "half", "visible_when": on_sale })
    );
    // No field may lose the one that its condition asks.
    let refused = site
        .post(&format!("/fields/{sale}/retire"), json!({}))
        .await;
    expect(&refused, 409, "in_use");
    // Settings that are not sent stay, and an empty one takes them away.
    let body = json!({ "name": "Sale", "shape": { "kind": "number" } });
    let path = format!("/fields/{more}");
    let same = site.write("PATCH", &path, body.clone()).await;
    let last = |answer: &Answer| {
        answer.body["fields"].as_array().unwrap().last().unwrap()["settings"].clone()
    };
    assert_eq!(last(&same)["section"], "Price");
    let mut body = body;
    body["settings"] = json!({});
    let empty = site.write("PATCH", &path, body).await;
    assert_eq!(last(&empty), json!({}));
    assert_eq!(
        site.post(&format!("/fields/{sale}/retire"), json!({}))
            .await
            .status,
        200
    );
    // Whether websites get the field would tell them the private value.
    let hidden = json!({ "settings": { "private": true } });
    let tick = json!({ "kind": "yes_no" });
    site.field(&article, "secret", tick, hidden).await;
    let on_secret = json!({ "field": "secret", "is": false });
    let number = json!({ "kind": "number" });
    let public = json!({ "settings": { "visible_when": on_secret } });
    let answer = site
        .try_field(&article, "hint", number.clone(), public)
        .await;
    assert_eq!(answer.body["error"]["fields"]["visible_when"], "private");
    let private = json!({ "settings": { "visible_when": on_secret, "private": true } });
    let answer = site.try_field(&article, "hint", number, private).await;
    assert_eq!(answer.status, 201, "{answer:?}");

    let kinds = site.get("/field-kinds").await;
    assert_eq!(
        kinds.body["kinds"].as_array().unwrap().len(),
        17,
        "{kinds:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_new_entry_starts_with_values() {
    let mut site = Site::new().await;
    let (article, quote) = (site.type_id("article").await, site.type_id("quote").await);
    let starts = |value: Value| json!({ "settings": { "default": value } });
    site.field(
        &article,
        "on_sale",
        json!({ "kind": "yes_no" }),
        starts(json!(false)),
    )
    .await;
    site.field(
        &article,
        "weight",
        json!({ "kind": "decimal", "places": 1 }),
        starts(json!("2")),
    )
    .await;
    site.field(
        &quote,
        "tone",
        json!({ "kind": "text" }),
        starts(json!("calm")),
    )
    .await;
    let given = json!({ "headline": "One", "weight": null, "sections": [{ "_type": "quote", "text": "Said" }] });
    let one = id(&site.article(given).await);
    let two = id(&site.article(json!({})).await);
    let read = async |site: &mut Site, entry: &str| {
        let path = format!("/entries/{entry}/document?language=en");
        site.get(&path).await.body["document"].clone()
    };
    let document = read(&mut site, &one).await;
    assert_eq!(
        (&document["on_sale"], document.get("weight")),
        (&json!(false), None)
    );
    assert_eq!(document["sections"][0]["tone"], "calm");
    assert_eq!(
        read(&mut site, &two).await,
        json!({ "on_sale": false, "weight": "2.0" })
    );
    // Later saves take what they get.
    assert_eq!(
        site.save(&two, "en", 1, json!({ "headline": "Two" }))
            .await
            .status,
        200
    );
    assert_eq!(read(&mut site, &two).await, json!({ "headline": "Two" }));
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_check_saves_nothing() {
    let mut site = Site::new().await;
    let article = site.type_id("article").await;
    let limited = json!({ "kind": "text", "shortest": 3, "pattern": { "matches": "[A-Z]+", "help": "Only capital letters." } });
    site.field(&article, "code", limited, json!({ "required": true }))
        .await;
    let ask = |document: Value, publish: bool| json!({ "type": "article", "language": "en", "document": document, "publish": publish });
    let nobody = "00000000-0000-0000-0000-000000000001";
    for (document, publish, problems) in [
        (json!({ "code": "ABC" }), true, json!([])),
        (json!({}), false, json!([])),
        (
            json!({}),
            true,
            json!([{ "path": "code", "problem": "required" }]),
        ),
        (
            json!({ "code": "AB" }),
            false,
            json!([{ "path": "code", "problem": "too_short", "expected": 3 }]),
        ),
        (
            json!({ "code": "abc" }),
            false,
            json!([{ "path": "code", "problem": "pattern", "expected": "Only capital letters." }]),
        ),
        (
            json!({ "related": [nobody] }),
            false,
            json!([{ "path": "related", "problem": "unknown_entry" }]),
        ),
    ] {
        let answer = site.post("/entries/check", ask(document, publish)).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        assert_eq!(answer.body["problems"], problems);
    }
    assert_eq!(site.test.really("select count(*) from entries").await, 0);
    let answer = site
        .post(
            "/entries/check",
            json!({ "type": "quote", "language": "en", "document": {} }),
        )
        .await;
    expect(&answer, 422, "invalid_fields");
    let answer = site
        .post(
            "/entries/check",
            json!({ "type": "article", "language": "de", "document": {} }),
        )
        .await;
    expect(&answer, 422, "invalid_fields");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_text_block_is_never_markup() {
    let mut site = Site::new().await;
    let article = site.type_id("article").await;
    site.field(&article, "old", json!({ "kind": "rich_text" }), json!({}))
        .await;
    let shape = json!({ "kind": "rich_text", "form": "blocks", "blocks": ["header"] });
    site.field(&article, "body", shape, json!({})).await;
    let line = |words: &str| json!({ "type": "paragraph", "content": [{ "type": "text", "text": words }] });
    let old = json!({ "type": "doc", "content": [line("<script>alert(1)</script>")] });
    let entry = id(&site.article(json!({ "old": old, "body": old })).await);
    let path = format!("/entries/{entry}/document?language=en");
    let document = site.get(&path).await.body["document"].clone();
    assert_eq!(document["old"], old, "scripts get the form that they know");
    let words = json!([{ "text": "<script>alert(1)</script>" }]);
    assert_eq!(document["body"]["blocks"][0]["data"]["text"], words);
    let blocks = site.get(&format!("{path}&blocks=true")).await.body["document"].clone();
    assert_eq!(blocks["old"]["blocks"], document["body"]["blocks"]);
    // The same text in either form is the same version.
    for same in [document.clone(), blocks.clone()] {
        let answer = site.save(&entry, "en", 1, same).await;
        assert_eq!(
            (answer.status.as_u16(), &answer.body["number"]),
            (200, &json!(1)),
            "{answer:?}"
        );
    }
    let html =
        json!({ "blocks": [{ "id": "a", "type": "paragraph", "data": { "text": "<b>x</b>" } }] });
    let answer = site.save(&entry, "en", 1, json!({ "body": html })).await;
    assert_eq!(
        problems(&answer),
        [("body/a".to_owned(), "wrong_block".to_owned())]
    );
}

/// What an entry holds from before texts had blocks.
#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_earlier_text_opens_as_blocks_and_is_not_rewritten() {
    let mut site = Site::new().await;
    let article = site.type_id("article").await;
    site.field(&article, "body", json!({ "kind": "rich_text" }), json!({}))
        .await;
    let entry = id(&site.article(json!({ "headline": "One" })).await);
    let count = site
        .test
        .as_owner(
            r#"with changed as (update entry_versions set document = document || '{"body": {"type": "doc", "content": [
                {"type": "bulletList", "content": [{"type": "listItem", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Hello"}]}]}]}]}}'
             returning 1) select count(*) from changed"#,
        )
        .await;
    assert_eq!(count.len(), 1);
    let path = format!("/entries/{entry}/document?language=en");
    let old = site.get(&path).await.body["document"].clone();
    assert_eq!(old["body"]["type"], "doc");
    let opened = site.get(&format!("{path}&blocks=true")).await;
    assert_eq!(opened.body["earlier_texts"], true, "{opened:?}");
    let blocks = opened.body["document"].clone();
    assert_eq!(
        blocks["body"]["blocks"][0]["data"]["items"][0]["content"][0]["text"],
        "Hello"
    );
    for same in [old, blocks.clone()] {
        let answer = site.save(&entry, "en", 1, same).await;
        assert_eq!(answer.body["number"], 1, "{answer:?}");
    }
    let mut changed = blocks;
    changed["headline"] = json!("Two");
    let saved = site.save(&entry, "en", 1, changed).await;
    assert_eq!(saved.body["number"], 2);
    assert_eq!(saved.body["earlier_texts"], false);
    let opened = site.get(&format!("{path}&blocks=true")).await;
    assert_eq!(opened.body["earlier_texts"], false, "{opened:?}");
    let kept = r#"select count(*) from entry_versions where (number = 1 and document -> 'body' ? 'type') or (number = 2 and document -> 'body' ? 'blocks')"#;
    assert_eq!(site.test.really(kept).await, 2);
}
