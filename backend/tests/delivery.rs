//! Publishing, what websites get, and looking at drafts.
//! Run with: cargo test --test delivery -- --ignored

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::{Answer, Browser, Shelf, Test};
use serde_json::{Value, json};

struct Site {
    test: Test,
    owner: Browser,
    base: String,
    key: String,
    _shelf: Shelf,
}

fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

impl Site {
    /// Articles with a headline, an address and a body in each language, and a price, a picture and others that all share.
    async fn new() -> Self {
        let (shelf, url) = Shelf::start().await;
        let test = Test::with(&[
            ("STORAGE_URL", &url),
            ("STORAGE_KEY_ID", "marked-id"),
            ("STORAGE_SECRET_KEY", "marked-storage-secret"),
            ("MEDIA_URL", "https://media.example.com/files"),
        ])
        .await;
        let mut owner = test.set_up().await;
        owner.add_phone().await;
        let project = owner.project("Example site").await;
        let mut site = Self {
            test,
            owner,
            base: format!("/projects/{project}"),
            key: String::new(),
            _shelf: shelf,
        };
        let quote = site.add_type("component", "quote").await;
        site.field(&quote, "text", json!({ "kind": "text" }), false)
            .await;
        let about = json!({ "kind": "reference", "types": ["article"] });
        let article = site.add_type("collection", "article").await;
        site.field(&quote, "about", about, false).await;
        for (key, shape, localized) in [
            ("headline", json!({ "kind": "text" }), true),
            ("address", json!({ "kind": "slug" }), true),
            ("price", json!({ "kind": "number" }), false),
            ("day", json!({ "kind": "date" }), false),
            (
                "tags",
                json!({ "kind": "choice", "many": true, "options": [{ "key": "new", "name": "New" }, { "key": "old", "name": "Old" }] }),
                false,
            ),
            (
                "picture",
                json!({ "kind": "media", "kinds": ["image"] }),
                false,
            ),
            (
                "related",
                json!({ "kind": "reference", "types": ["article"], "many": true }),
                false,
            ),
            (
                "sections",
                json!({ "kind": "blocks", "components": ["quote"] }),
                true,
            ),
        ] {
            site.field(&article, key, shape, localized).await;
        }
        site.release_types().await;
        site.key = site.new_key("secret", "production", false).await;
        site
    }

    async fn post(&mut self, path: &str, body: Value) -> Answer {
        self.owner.post(&format!("{}{path}", self.base), body).await
    }

    async fn write(&mut self, method: &str, path: &str, body: Value) -> Answer {
        let path = format!("{}{path}", self.base);
        self.owner.write(method, &path, body).await
    }

    async fn get(&mut self, path: &str) -> Answer {
        self.owner.get(&format!("{}{path}", self.base)).await
    }

    async fn release_types(&mut self) {
        let base = self.base.clone();
        self.owner
            .release_types(&self.test, &base, "production")
            .await;
    }

    async fn add_type(&mut self, kind: &str, key: &str) -> String {
        let body = json!({ "kind": kind, "key": key, "name": key });
        text(&self.post("/types", body).await.body["id"])
    }

    async fn field(&mut self, of: &str, key: &str, shape: Value, localized: bool) {
        let body = json!({ "key": key, "name": key, "shape": shape, "localized": localized, "required": key == "headline" });
        let answer = self.post(&format!("/types/{of}/fields"), body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
    }

    async fn new_key(&mut self, kind: &str, environment: &str, drafts: bool) -> String {
        let body = json!({ "name": "Website", "kind": kind, "environment": environment, "drafts": drafts, "lifetime": "180_days" });
        let answer = self.post("/keys", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["key"])
    }

    async fn article(&mut self, document: Value) -> String {
        let body = json!({ "type": "article", "document": document });
        let answer = self.post("/entries", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["id"])
    }

    async fn save(&mut self, entry: &str, language: &str, number: i32, document: Value) {
        let body = json!({ "language": language, "number": number, "document": document });
        let answer = self.post(&format!("/entries/{entry}/document"), body).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    async fn publish_to(
        &mut self,
        environment: &str,
        entry: &str,
        language: &str,
        number: i32,
    ) -> Answer {
        let body = json!({ "environment": environment, "language": language, "number": number });
        self.post(&format!("/entries/{entry}/publish"), body).await
    }

    async fn publish(&mut self, entry: &str, language: &str, number: i32) {
        let answer = self.publish_to("production", entry, language, number).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    async fn unpublish(&mut self, environment: &str, entry: &str, language: &str) {
        let body = json!({ "environment": environment, "language": language });
        let answer = self
            .post(&format!("/entries/{entry}/unpublish"), body)
            .await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    async fn state(&mut self, entry: &str) -> Value {
        self.get(&format!("/entries/{entry}")).await.body["state"].clone()
    }

    async fn ask(&mut self, key: &str, path: &str, more: &[(&str, &str)]) -> Answer {
        let mut request = Request::get(format!("/delivery/v1{path}"))
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {key}"));
        for (name, value) in more {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::empty()).unwrap();
        self.owner.send(request).await
    }

    async fn read(&mut self, path: &str) -> Answer {
        let key = self.key.clone();
        self.ask(&key, path, &[]).await
    }

    /// The headlines of a list, in its order.
    async fn headlines(&mut self, key: &str, query: &str) -> Vec<String> {
        let answer = self
            .ask(key, &format!("/content/article?{query}"), &[])
            .await;
        assert_eq!(answer.status, 200, "{answer:?}");
        let entries = answer.body["entries"].as_array().unwrap();
        entries
            .iter()
            .map(|entry| text(&entry["content"]["headline"]))
            .collect()
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn websites_get_what_was_published_and_nothing_else() {
    let mut site = Site::new().await;
    let entry = site
        .article(json!({ "address": "opening-hours", "price": 10 }))
        .await;
    expect(
        &site.read("/content/article/opening-hours").await,
        404,
        "not_found",
    );
    assert_eq!(site.state(&entry).await, "draft");

    // A draft may be unfinished. A website may not.
    let answer = site.publish_to("production", &entry, "en", 1).await;
    expect(&answer, 422, "invalid_content");
    assert_eq!(
        answer.body["error"]["problems"],
        json!([{ "path": "headline", "problem": "required" }])
    );

    let first = json!({ "headline": "Opening hours", "address": "opening-hours", "price": 10 });
    site.save(&entry, "en", 1, first.clone()).await;
    expect(
        &site.publish_to("production", &entry, "en", 1).await,
        409,
        "changed_meanwhile",
    );
    site.publish(&entry, "en", 2).await;
    assert_eq!(site.state(&entry).await, "live");

    let answer = site.read("/content/article/opening-hours").await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.body["content"], first);
    assert_eq!(
        (&answer.body["type"], &answer.body["languages"]),
        (&json!("article"), &json!(["en"]))
    );
    let by_id = site.read(&format!("/content/article/{entry}")).await;
    assert_eq!(by_id.text, answer.text);

    // A later save changes nothing for visitors.
    let second = json!({ "headline": "New hours", "address": "new-hours", "price": 12 });
    site.save(&entry, "en", 2, second.clone()).await;
    assert_eq!(site.state(&entry).await, "changed");
    assert_eq!(
        site.read("/content/article/opening-hours").await.text,
        answer.text
    );
    expect(
        &site.read("/content/article/new-hours").await,
        404,
        "not_found",
    );

    site.publish(&entry, "en", 3).await;
    expect(
        &site.read("/content/article/opening-hours").await,
        404,
        "not_found",
    );
    let newer = site.read("/content/article/new-hours").await;
    assert_eq!(newer.body["content"], second);
    assert_eq!(
        newer.body["first_published_at"],
        answer.body["first_published_at"]
    );

    let refused = site
        .write("DELETE", &format!("/entries/{entry}"), json!({}))
        .await;
    expect(&refused, 409, "still_live");
    site.unpublish("production", &entry, "en").await;
    expect(
        &site.read("/content/article/new-hours").await,
        404,
        "not_found",
    );
    assert_eq!(site.state(&entry).await, "draft");
    let events = site.test.count("select count(*) from audit_events where action in ('entry.published', 'entry.unpublished')");
    assert_eq!(events.await, 3);
    let gone = site
        .write("DELETE", &format!("/entries/{entry}"), json!({}))
        .await;
    assert_eq!(gone.status, 200);
    expect(
        &site.publish_to("production", &entry, "en", 3).await,
        409,
        "entry_deleted",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_main_language_shares_its_values_and_comes_first() {
    let mut site = Site::new().await;
    let answer = site.post("/languages", json!({ "code": "de" })).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let other = site
        .article(json!({ "headline": "Other", "address": "other" }))
        .await;
    let entry = site
        .article(
            json!({ "headline": "Hours", "address": "hours", "price": 10, "related": [other],
            "sections": [{ "_type": "quote", "text": "Only English" }] }),
        )
        .await;
    site.save(
        &entry,
        "de",
        0,
        json!({ "headline": "Zeiten", "address": "zeiten" }),
    )
    .await;
    expect(
        &site.publish_to("production", &entry, "de", 1).await,
        409,
        "main_language_first",
    );
    let answer = site.publish_to("production", &entry, "en", 1).await;
    let missing = answer.body["missing"].as_array().unwrap();
    assert_eq!((missing.len(), &missing[0]["title"]), (1, &json!("Other")));
    assert_eq!(site.state(&entry).await, "changed");
    site.publish(&entry, "de", 1).await;
    site.publish(&other, "en", 1).await;
    assert_eq!(site.state(&entry).await, "live");

    let answer = site.read("/content/article/zeiten?language=de").await;
    let content = &answer.body["content"];
    assert_eq!(
        (&content["headline"], &content["price"]),
        (&json!("Zeiten"), &json!(10))
    );
    // What belongs to one language never fills a gap in another. An entry that is not translated says so.
    assert!(content.get("sections").is_none(), "{content}");
    let related = &content["related"][0];
    assert_eq!(
        (&related["language"], &related["slug"]),
        (&json!("en"), &json!("other"))
    );
    assert!(related.get("content").is_none());
    assert_eq!(answer.body["languages"], json!(["de", "en"]));
    expect(
        &site.read("/content/article/zeiten").await,
        404,
        "not_found",
    );
    let key = site.key.clone();
    assert_eq!(
        site.headlines(&key, "language=de&where.price=10").await,
        ["Zeiten"]
    );
    expect(
        &site.read("/content/article?language=fr").await,
        422,
        "invalid_fields",
    );
    let languages = site.read("/languages").await;
    assert_eq!(
        languages.body["languages"],
        json!([{ "code": "en", "main": true }, { "code": "de", "main": false }])
    );

    site.unpublish("production", &entry, "en").await;
    expect(
        &site.read("/content/article/zeiten?language=de").await,
        404,
        "not_found",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_translation_is_found_by_an_address_that_all_languages_share() {
    let mut site = Site::new().await;
    let answer = site.post("/languages", json!({ "code": "de" })).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let page = site.add_type("collection", "page").await;
    for (key, kind, localized) in [("headline", "text", true), ("path", "slug", false)] {
        site.field(&page, key, json!({ "kind": kind }), localized)
            .await;
    }
    site.release_types().await;
    let hook = json!({ "name": "Website", "url": "https://www.example.com/", "environment": "production", "events": ["entry.published", "entry.unpublished"] });
    assert_eq!(site.post("/webhooks", hook).await.status, 201);
    let mut entries = Vec::new();
    for (path, german) in [("lighthouse", "Leuchtturm"), ("harbour", "Hafen")] {
        let body = json!({ "type": "page", "document": { "headline": path, "path": path } });
        let entry = text(&site.post("/entries", body).await.body["id"]);
        site.save(&entry, "de", 0, json!({ "headline": german }))
            .await;
        site.publish(&entry, "en", 1).await;
        site.publish(&entry, "de", 1).await;
        entries.push(entry);
    }

    for (path, german) in [("lighthouse", "Leuchtturm"), ("harbour", "Hafen")] {
        let there = site
            .read(&format!("/content/page/{path}?language=de"))
            .await;
        assert_eq!(there.status, 200, "{there:?}");
        assert_eq!(
            (&there.body["language"], &there.body["slug"]),
            (&json!("de"), &json!(path))
        );
        assert_eq!(
            there.body["content"],
            json!({ "headline": german, "path": path })
        );
    }
    let list = site.read("/content/page?language=de").await;
    let mut slugs: Vec<_> = list.body["entries"].as_array().unwrap().iter().collect();
    slugs.sort_by_key(|entry| entry["slug"].to_string());
    assert_eq!(
        (&slugs[0]["slug"], &slugs[1]["slug"]),
        (&json!("harbour"), &json!("lighthouse"))
    );

    // The address moves for every language as soon as the main one is published again.
    let moved = json!({ "headline": "lighthouse", "path": "old-lighthouse" });
    site.save(&entries[0], "en", 1, moved).await;
    let drafts = site.new_key("secret", "production", true).await;
    for (key, path, status) in [
        (site.key.clone(), "lighthouse", 200),
        (site.key.clone(), "old-lighthouse", 404),
        (drafts.clone(), "lighthouse", 404),
        (drafts, "old-lighthouse", 200),
    ] {
        let path = format!("/content/page/{path}?language=de");
        assert_eq!(site.ask(&key, &path, &[]).await.status, status, "{path}");
    }
    site.publish(&entries[0], "en", 2).await;
    let gone = site.read("/content/page/lighthouse?language=de").await;
    expect(&gone, 404, "not_found");
    let there = site.read("/content/page/old-lighthouse?language=de").await;
    assert_eq!(there.body["slug"], "old-lighthouse", "{there:?}");

    // A preview needs the address too, also of a language that has none of its own.
    let environments = site.get("/environments").await.body;
    let mut environments = environments["environments"].as_array().unwrap().iter();
    let production = environments
        .find(|one| one["kind"] == "production")
        .unwrap();
    let place = json!({ "host": "www.example.com", "environment": "production" });
    assert_eq!(site.post("/websites", place).await.status, 201);
    site.test
        .as_owner("update websites set state = 'verified', verified_at = now()")
        .await;
    let production = format!("/environments/{}", text(&production["id"]));
    let answer = site
        .write(
            "PATCH",
            &production,
            json!({ "preview_origin": "https://www.example.com" }),
        )
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let path = json!({ "name": "Page", "preview_path": "/{language}/{slug}" });
    let answer = site.write("PATCH", &format!("/types/{page}"), path).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let answer = site
        .post(
            &format!("/entries/{}/preview", entries[0]),
            json!({ "environment": "production", "language": "de" }),
        )
        .await;
    assert_eq!(
        answer.body["url"], "https://www.example.com/de/old-lighthouse",
        "{answer:?}"
    );

    // Webhooks name the page of the translation, also when it goes offline, alone or with the main language.
    site.unpublish("production", &entries[0], "de").await;
    site.unpublish("production", &entries[1], "en").await;
    let rows = site
        .test
        .as_owner("select body from webhook_messages where body like '%\"language\":\"de\"%' order by body::json ->> 'timestamp'")
        .await;
    let said: Vec<_> = rows
        .iter()
        .map(|row| {
            let body: Value = serde_json::from_str(sqlx::Row::get(row, 0)).unwrap();
            assert!(body["data"].get("old_slug").is_none(), "{body}");
            (text(&body["type"]), text(&body["data"]["slug"]))
        })
        .collect();
    let said: Vec<_> = said.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(
        said,
        [
            ("entry.published", "lighthouse"),
            ("entry.published", "harbour"),
            ("entry.unpublished", "old-lighthouse"),
            ("entry.unpublished", "harbour")
        ]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn lists_are_filtered_sorted_and_paged() {
    let mut site = Site::new().await;
    for (headline, price, day, tags) in [
        ("A", 5, "2026-01-05", json!(["new"])),
        ("B", 20, "2026-01-01", json!(["new", "old"])),
        ("C", 9, "2026-01-03", json!(["old"])),
    ] {
        let document = json!({ "headline": headline, "address": headline.to_lowercase(), "price": price, "day": day, "tags": tags });
        let entry = site.article(document).await;
        site.publish(&entry, "en", 1).await;
    }
    let bare = site
        .article(json!({ "headline": "D", "address": "d" }))
        .await;
    site.publish(&bare, "en", 1).await;
    let key = site.key.clone();
    for (query, found) in [
        ("", vec!["D", "C", "B", "A"]),
        ("sort=price", vec!["A", "C", "B", "D"]),
        ("sort=-price", vec!["B", "C", "A", "D"]),
        ("sort=day", vec!["B", "C", "A", "D"]),
        ("where.price=9", vec!["C"]),
        ("where.price.from=9&sort=price", vec!["C", "B"]),
        ("where.price.to=9&where.tags=new", vec!["A"]),
        (
            "where.day.from=2026-01-02&where.day.to=2026-01-04",
            vec!["C"],
        ),
        ("where.tags=old&sort=headline", vec!["B", "C"]),
        ("where.address=b", vec!["B"]),
        ("per_page=3&page=2&sort=headline", vec!["D"]),
        ("page=9", vec![]),
    ] {
        assert_eq!(site.headlines(&key, query).await, found, "{query}");
    }
    let page = site.read("/content/article?per_page=3&page=2").await.body;
    assert_eq!(
        (&page["total"], &page["page"], &page["per_page"]),
        (&json!(4), &json!(2), &json!(3))
    );

    for (query, field, problem) in [
        ("where.prise=9", "where", "unknown_field"),
        ("where.price=cheap", "where", "wrong_kind"),
        ("where.sections=x", "where", "wrong_kind"),
        ("where.tags.from=a", "where", "wrong_kind"),
        ("where.price.above=9", "where", "unknown"),
        ("sort=tags", "sort", "unknown_field"),
        ("per_page=101", "per_page", "out_of_range"),
        ("page=0", "page", "out_of_range"),
        ("include=4", "include", "out_of_range"),
        ("limit=5", "query", "unknown"),
        ("page=1&page=2", "query", "twice"),
    ] {
        let answer = site.read(&format!("/content/article?{query}")).await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"][field], problem, "{query}");
    }
    expect(&site.read("/content/quote").await, 404, "not_found");
    expect(&site.read("/content/nothing").await, 404, "not_found");
    expect(&site.read("/single/article").await, 404, "not_found");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn others_come_as_deep_as_asked_and_circles_end() {
    let mut site = Site::new().await;
    site.test
        .as_owner(
            "insert into media (project_id, id, name, file_name, folder, state, bytes, kind, content_type, extension, width, height, sizes, descriptions, visibility)
             select id, '019b0000-0000-7000-8000-000000000001', 'Harbour.jpg', 'harbour', repeat('a', 32), 'ready', 5, 'image', 'image/jpeg', 'jpg', 900, 600, '{320}', '{\"en\": \"A harbour\"}', 'public'
             from projects returning 1",
        )
        .await;
    let picture = "019b0000-0000-7000-8000-000000000001";
    let one = site
        .article(json!({ "headline": "One", "address": "one", "picture": picture }))
        .await;
    let two = site
        .article(json!({ "headline": "Two", "related": [one], "sections": [{ "_type": "quote", "_key": "k1", "text": "Said", "about": one }] }))
        .await;
    let hidden = site.article(json!({ "headline": "Hidden" })).await;
    site.save(&one, "en", 1, json!({ "headline": "One", "address": "one", "picture": picture, "related": [two, hidden] })).await;
    site.publish(&one, "en", 2).await;
    site.publish(&two, "en", 1).await;

    let flat = site.read("/content/article/one").await.body["content"].clone();
    assert_eq!(
        flat["related"].as_array().unwrap().len(),
        1,
        "what is not published is left out"
    );
    assert_eq!(flat["related"][0]["id"], two);
    assert_eq!(flat["picture"]["description"], "A harbour");
    let url = text(&flat["picture"]["url"]);
    assert!(
        url.starts_with("https://media.example.com/files/") && url.ends_with("/harbour.jpg"),
        "{url}"
    );
    assert!(text(&flat["picture"]["sizes"][0]["url"]).ends_with("/harbour-320.jpg"));
    assert!(flat["picture"].get("uploaded_by").is_none());

    let deep = site.read("/content/article/one?include=3").await.body;
    let second = &deep["content"]["related"][0]["content"];
    assert_eq!(second["sections"][0]["_key"], "k1");
    assert_eq!(second["sections"][0]["about"]["content"]["headline"], "One");
    let third = &second["related"][0]["content"]["related"][0]["content"];
    assert_eq!(third["headline"], "Two");
    assert!(third["related"][0].get("content").is_none());

    // The file is on a website, although no draft shows it any more.
    site.save(
        &one,
        "en",
        2,
        json!({ "headline": "One", "address": "one" }),
    )
    .await;
    let refused = site
        .write("DELETE", &format!("/media/{picture}"), json!({}))
        .await;
    expect(&refused, 409, "in_use");
    site.unpublish("production", &one, "en").await;
    let gone = site
        .write("DELETE", &format!("/media/{picture}"), json!({}))
        .await;
    assert_eq!(gone.status, 204);

    let field = site.get("/types").await.body["types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|of| of["key"] == "article")
        .unwrap()["fields"][0]["id"]
        .clone();
    site.post(&format!("/fields/{}/retire", text(&field)), json!({}))
        .await;
    site.release_types().await;
    let retired = site.read(&format!("/content/article/{two}")).await;
    assert!(retired.body["content"].get("headline").is_none());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn staging_shows_production_until_it_has_something_newer() {
    let mut site = Site::new().await;
    assert_eq!(site.post("/environments", json!({})).await.status, 201);
    let staging = site.new_key("secret", "staging", false).await;
    let production = site.key.clone();
    let entry = site
        .article(json!({ "headline": "First", "address": "a" }))
        .await;
    site.publish(&entry, "en", 1).await;
    assert_eq!(site.headlines(&staging, "").await, ["First"]);

    site.save(
        &entry,
        "en",
        1,
        json!({ "headline": "Second", "address": "a" }),
    )
    .await;
    let answer = site.publish_to("staging", &entry, "en", 2).await;
    assert_eq!(answer.body["entry"]["state"], "changed");
    assert_eq!(answer.body["entry"]["live"].as_array().unwrap().len(), 2);
    assert_eq!(site.headlines(&staging, "").await, ["Second"]);
    assert_eq!(site.headlines(&production, "").await, ["First"]);
    let only = site
        .article(json!({ "headline": "Only here", "address": "b" }))
        .await;
    site.publish_to("staging", &only, "en", 1).await;
    assert_eq!(site.headlines(&production, "").await, ["First"]);
    assert_eq!(
        site.headlines(&staging, "sort=headline").await,
        ["Only here", "Second"]
    );

    site.save(
        &entry,
        "en",
        2,
        json!({ "headline": "Third", "address": "a" }),
    )
    .await;
    site.publish(&entry, "en", 3).await;
    assert_eq!(site.headlines(&staging, "where.address=a").await, ["Third"]);
    // Taking the older copy off staging leaves what production shows.
    site.unpublish("staging", &entry, "en").await;
    assert_eq!(site.headlines(&staging, "where.address=a").await, ["Third"]);

    // Two entries can swap an address among the drafts. The website never has both.
    let taker = site
        .article(json!({ "headline": "Taker", "address": "c" }))
        .await;
    site.save(
        &entry,
        "en",
        3,
        json!({ "headline": "Third", "address": "moved" }),
    )
    .await;
    site.save(
        &taker,
        "en",
        1,
        json!({ "headline": "Taker", "address": "a" }),
    )
    .await;
    let refused = site.publish_to("production", &taker, "en", 2).await;
    expect(&refused, 422, "invalid_content");
    assert_eq!(
        refused.body["error"]["problems"][0]["problem"],
        "taken_live"
    );
    site.publish(&entry, "en", 4).await;
    site.publish(&taker, "en", 2).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_answer_can_be_kept_and_asked_about() {
    let mut site = Site::new().await;
    let entry = site
        .article(json!({ "headline": "One", "address": "one" }))
        .await;
    site.publish(&entry, "en", 1).await;
    let answer = site.read("/content/article").await;
    let tag = answer.headers["etag"].to_str().unwrap().to_owned();
    assert_eq!(answer.headers["cache-control"], "private, no-cache");
    let vary: Vec<_> = answer.headers.get_all("vary").iter().collect();
    assert_eq!(vary, ["Authorization", "Origin"]);
    let key = site.key.clone();
    let same = site
        .ask(&key, "/content/article", &[("if-none-match", &tag)])
        .await;
    assert_eq!((same.status.as_u16(), same.text.as_str()), (304, ""));
    site.save(
        &entry,
        "en",
        1,
        json!({ "headline": "Two", "address": "one" }),
    )
    .await;
    site.publish(&entry, "en", 2).await;
    let newer = site
        .ask(&key, "/content/article", &[("if-none-match", &tag)])
        .await;
    assert_eq!(newer.status, 200);
    // Errors are never kept.
    let answer = site.read("/content/nothing").await;
    assert_eq!(answer.headers["cache-control"], "no-store");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn only_a_key_for_drafts_and_a_fresh_token_show_drafts() {
    let mut site = Site::new().await;
    let one = site
        .article(json!({ "headline": "Live one", "address": "one" }))
        .await;
    site.publish(&one, "en", 1).await;
    site.save(
        &one,
        "en",
        1,
        json!({ "headline": "Draft one", "address": "one" }),
    )
    .await;
    let two = site
        .article(json!({ "headline": "Draft two", "address": "two" }))
        .await;
    let drafts = site.new_key("secret", "production", true).await;
    assert_eq!(
        site.headlines(&drafts, "sort=headline").await,
        ["Draft one", "Draft two"]
    );
    let key = site.key.clone();
    assert_eq!(site.headlines(&key, "").await, ["Live one"]);

    // Previews need a website of the environment and a place on it.
    let ask = json!({ "environment": "development", "language": "en" });
    let path = format!("/entries/{one}/preview");
    expect(&site.post(&path, ask.clone()).await, 409, "no_preview");
    let environments = site.get("/environments").await.body;
    let development = environments["environments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|found| found["kind"] == "development")
        .unwrap()["id"]
        .clone();
    let development = format!("/environments/{}", text(&development));
    for wrong in [
        "https://evil.example",
        "http://localhost.evil.example",
        "javascript:alert(1)",
        "null",
    ] {
        let answer = site
            .write("PATCH", &development, json!({ "preview_origin": wrong }))
            .await;
        expect(&answer, 422, "invalid_fields");
    }
    let origin = "http://localhost:4000";
    let answer = site
        .write(
            "PATCH",
            &development,
            json!({ "preview_origin": format!("{origin}/") }),
        )
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let types = site.get("/types").await.body;
    let article = types["types"]
        .as_array()
        .unwrap()
        .iter()
        .find(|of| of["key"] == "article")
        .unwrap();
    let article = format!("/types/{}", text(&article["id"]));
    let wrong = site
        .write(
            "PATCH",
            &article,
            json!({ "name": "Article", "preview_path": "//evil.example" }),
        )
        .await;
    expect(&wrong, 422, "invalid_fields");
    site.write(
        "PATCH",
        &article,
        json!({ "name": "Article", "preview_path": "/articles/{slug}" }),
    )
    .await;

    let answer = site.post(&path, ask.clone()).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(
        (&answer.body["url"], &answer.body["origin"]),
        (&json!(format!("{origin}/articles/one")), &json!(origin))
    );
    let token = text(&answer.body["token"]);
    // This one entry as a draft. Everything else as visitors see it.
    assert_eq!(site.headlines(&token, "").await, ["Draft one"]);
    let hidden = site.ask(&token, "/content/article/two", &[]).await;
    expect(&hidden, 404, "not_found");
    let there = site
        .ask(&token, "/content/article/one", &[("origin", origin)])
        .await;
    assert_eq!(there.status, 200);
    let elsewhere = site
        .ask(
            &token,
            "/content/article/one",
            &[("origin", "https://evil.example")],
        )
        .await;
    expect(&elsewhere, 403, "origin_not_allowed");
    let last = if token.ends_with('A') { "B" } else { "A" };
    let forged = format!("{}{last}", &token[..token.len() - 1]);
    expect(
        &site.ask(&forged, "/content/article", &[]).await,
        401,
        "key_invalid",
    );
    let nameless = site.article(json!({ "headline": "No address" })).await;
    let answer = site
        .post(&format!("/entries/{nameless}/preview"), ask)
        .await;
    expect(&answer, 409, "no_address");
    assert_eq!(
        site.post(
            &format!("/entries/{two}/preview"),
            json!({ "environment": "production", "language": "en" })
        )
        .await
        .code(),
        "no_preview"
    );

    // A token dies with its project, although nobody revoked it.
    assert_eq!(site.post("/archive", json!({})).await.status, 200);
    expect(
        &site.ask(&token, "/content/article", &[]).await,
        401,
        "key_invalid",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_only_entry_of_a_type_needs_no_name() {
    let mut site = Site::new().await;
    let settings = site.add_type("single", "settings").await;
    site.field(&settings, "headline", json!({ "kind": "text" }), true)
        .await;
    site.release_types().await;
    expect(&site.read("/single/settings").await, 404, "not_found");
    let answer = site
        .post(
            "/entries",
            json!({ "type": "settings", "document": { "headline": "Welcome" } }),
        )
        .await;
    let entry = text(&answer.body["id"]);
    site.publish(&entry, "en", 1).await;
    let answer = site.read("/single/settings").await;
    assert_eq!(answer.body["content"], json!({ "headline": "Welcome" }));
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn fields_never_show_a_hidden_one() {
    let mut site = Site::new().await;
    let far = site
        .article(json!({ "headline": "Far", "address": "far", "price": 3 }))
        .await;
    site.publish(&far, "en", 1).await;
    let near = site
        .article(json!({ "headline": "Near", "address": "near", "price": 2, "related": [far],
                         "sections": [{ "_type": "quote", "_key": "a1", "text": "Said", "about": far }] }))
        .await;
    site.publish(&near, "en", 1).await;
    // They point to each other, so each comes up inside the other.
    let back = json!({ "headline": "Far", "address": "far", "price": 3, "related": [near] });
    site.save(&far, "en", 1, back).await;
    site.publish(&far, "en", 2).await;

    let answer = site.read("/content/article/near?fields=headline").await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.body["content"], json!({ "headline": "Near" }));
    assert_eq!(answer.body["slug"], "near");
    assert_eq!(answer.body["languages"], json!(["en"]));
    let answer = site
        .read("/content/article?fields=price,%20headline&sort=price&where.price.from=1")
        .await;
    let entries = answer.body["entries"].as_array().unwrap();
    let contents: Vec<_> = entries.iter().map(|entry| &entry["content"]).collect();
    assert_eq!(
        contents,
        [
            &json!({ "headline": "Near", "price": 2 }),
            &json!({ "headline": "Far", "price": 3 })
        ]
    );
    // An empty field is missing, as always, and a component comes whole.
    let answer = site.read("/content/article/near?fields=day,sections").await;
    let content = answer.body["content"].as_object().unwrap();
    assert_eq!(content.keys().collect::<Vec<_>>(), ["sections"]);
    assert_eq!(content["sections"][0]["text"], "Said");
    assert_eq!(content["sections"][0]["about"]["slug"], "far");

    // Others come whole, also when the entry itself comes up again below them.
    let answer = site
        .read("/content/article/near?fields=related&include=2")
        .await;
    let content = &answer.body["content"];
    assert!(content.get("headline").is_none());
    assert_eq!(content["related"][0]["content"]["headline"], "Far");
    let again = &content["related"][0]["content"]["related"][0]["content"];
    assert_eq!(
        (&again["headline"], &again["price"]),
        (&json!("Near"), &json!(2))
    );
    assert_eq!(again["sections"][0]["about"]["slug"], "far");

    // One that production does not know yet, one of a component, a retired one, and nothing at all.
    let types = site.get("/types").await;
    let types = types.body["types"].as_array().unwrap().clone();
    let article = types.iter().find(|of| of["key"] == "article").unwrap();
    let id = text(&article["id"]);
    site.field(&id, "margin", json!({ "kind": "number" }), false)
        .await;
    let price = article["fields"].as_array().unwrap();
    let price = price.iter().find(|field| field["key"] == "price").unwrap();
    let path = format!("/fields/{}/retire", text(&price["id"]));
    assert_eq!(site.post(&path, json!({})).await.status, 200);
    let refused = async |site: &mut Site, key: &str, fields: &str| {
        for path in ["/content/article", "/content/article/near"] {
            let path = format!("{path}?fields={fields}");
            let answer = site.ask(key, &path, &[]).await;
            expect(&answer, 422, "invalid_fields");
            let problem = &answer.body["error"]["fields"];
            assert_eq!(problem, &json!({ "fields": "unknown_field" }));
            assert!(!answer.text.contains("margin"), "{answer:?}");
        }
    };
    let live = site.key.clone();
    let development = site.new_key("secret", "development", false).await;
    for fields in ["margin", "headline,margin", "text", "", "headline,", "id"] {
        refused(&mut site, &live, fields).await;
    }
    // Retired is only in development so far.
    let answer = site.read("/content/article/near?fields=price").await;
    assert_eq!(answer.body["content"], json!({ "price": 2 }));
    refused(&mut site, &development, "price").await;
    let path = "/content/article/near?fields=margin";
    let answer = site.ask(&development, path, &[]).await;
    assert_eq!(answer.body["content"], json!({}), "{answer:?}");
    // The list of an environment says the same as its answers.
    let known = async |site: &mut Site, query: &str| {
        let answer = site.get(&format!("/types{query}")).await;
        let types = answer.body["types"].as_array().unwrap().clone();
        let article = types.into_iter().find(|of| of["key"] == "article").unwrap();
        let of = |key: &str| {
            let mut fields = article["fields"].as_array().unwrap().iter();
            let field = fields.find(|field| field["key"] == key)?;
            Some(field["retired_at"].is_null())
        };
        (of("price"), of("margin"))
    };
    let production = "?environment=production";
    assert_eq!(known(&mut site, production).await, (Some(true), None));
    for newest in ["", "?environment=development"] {
        assert_eq!(known(&mut site, newest).await, (Some(false), Some(true)));
    }
    site.release_types().await;
    refused(&mut site, &live, "price").await;
    assert_eq!(known(&mut site, production).await.1, Some(true));
    let twice = site
        .read("/content/article?fields=headline&fields=address")
        .await;
    expect(&twice, 422, "invalid_fields");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_pass_of_the_explorer_reads_no_draft() {
    let mut site = Site::new().await;
    let entry = site
        .article(json!({ "headline": "Shown", "address": "shown" }))
        .await;
    site.publish(&entry, "en", 1).await;
    let changed = json!({ "headline": "Secret plan", "address": "shown" });
    site.save(&entry, "en", 1, changed).await;
    let draft = site
        .article(json!({ "headline": "Secret draft", "address": "draft" }))
        .await;
    let tried = site
        .article(json!({ "headline": "Tried out", "address": "tried" }))
        .await;
    let answer = site.publish_to("development", &tried, "en", 1).await;
    assert_eq!(answer.status, 200, "{answer:?}");

    let pass = async |site: &mut Site, environment: &str| {
        let body = json!({ "environment": environment });
        let answer = site.post("/explorer/pass", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        let ends_at = text(&answer.body["ends_at"]);
        let format = &time::format_description::well_known::Rfc3339;
        let left = time::OffsetDateTime::parse(&ends_at, format).unwrap()
            - time::OffsetDateTime::now_utc();
        assert!((590..=600).contains(&left.whole_seconds()), "{left}");
        text(&answer.body["pass"])
    };
    let live = pass(&mut site, "production").await;
    let development = pass(&mut site, "development").await;
    assert_eq!(site.headlines(&live, "").await, ["Shown"]);
    let both = site.headlines(&development, "sort=headline").await;
    assert_eq!(both, ["Shown", "Tried out"]);
    for (pass, name) in [
        (&live, "draft"),
        (&live, "tried"),
        (&live, draft.as_str()),
        (&live, tried.as_str()),
        (&development, "draft"),
        (&development, draft.as_str()),
    ] {
        let path = format!("/content/article/{name}");
        expect(&site.ask(pass, &path, &[]).await, 404, "not_found");
    }
    let one = site.ask(&live, "/content/article/shown", &[]).await;
    assert_eq!(one.body["content"]["headline"], "Shown");
    assert!(!one.text.contains("Secret"));
    let archived = site.post("/environments", json!({})).await;
    let all = archived.body["environments"].as_array().unwrap();
    let staging = all.iter().find(|one| one["kind"] == "staging").unwrap();
    let path = format!("/environments/{}/archive", text(&staging["id"]));
    assert!(site.post(&path, json!({})).await.status.is_success());
    let body = json!({ "environment": "staging" });
    let answer = site.post("/explorer/pass", body).await;
    expect(&answer, 409, "environment_archived");
}
