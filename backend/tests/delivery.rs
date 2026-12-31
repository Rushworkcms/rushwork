//! Publishing, what websites get, and looking at drafts.
//! Run with: cargo test --test delivery -- --ignored

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::{Answer, Browser, Shelf, Test};
use serde_json::{Value, json};
use sqlx::Row;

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

    async fn type_of(&mut self, key: &str) -> Value {
        let types = self.get("/types").await.body;
        let types = types["types"].as_array().unwrap();
        types.iter().find(|of| of["key"] == key).unwrap().clone()
    }

    /// Changes the settings of a field, and nothing else.
    async fn set(&mut self, of: &str, key: &str, settings: Value) -> Answer {
        let of = self.type_of(of).await;
        let fields = of["fields"].as_array().unwrap();
        let field = fields.iter().find(|field| field["key"] == key).unwrap();
        let body = json!({ "name": field["name"], "shape": field["shape"], "required": field["required"],
                           "localized": field["localized"], "settings": settings });
        self.write("PATCH", &format!("/fields/{}", text(&field["id"])), body)
            .await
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

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn renamed_fields_keep_their_values_everywhere() {
    let mut site = Site::new().await;
    let own = site.new_key("secret", "development", false).await;
    let live = site.key.clone();
    let quote = json!({ "_type": "quote", "_key": "q", "text": "Said" });
    let first = json!({ "headline": "First", "address": "first", "price": 1, "day": "2026-01-01", "sections": [quote] });
    let entry = site.article(first.clone()).await;
    site.publish_to("development", &entry, "en", 1).await;
    site.publish(&entry, "en", 1).await;
    let path = "/content/article/first";
    let before = site.ask(&live, path, &[]).await.body["content"].clone();

    // Two fields swap their keys, which works only within one statement. A field of a component gets a new one too.
    let rename = "update content_fields set key = case key
        when 'price' then 'day' when 'day' then 'price' when 'headline' then 'name' when 'address' then 'link' when 'text' then 'words' else key end returning 1";
    site.test.as_owner(rename).await;
    let quote = json!({ "_type": "quote", "_key": "q", "words": "Said" });
    let renamed = json!({ "name": "First", "link": "first", "day": 1, "price": "2026-01-01", "sections": [quote] });
    let shown = site
        .get(&format!("/entries/{entry}/document?language=en&number=1"))
        .await;
    assert_eq!(shown.body["document"], renamed);

    // Development has the new names, and production the old ones until a release.
    let there = site.ask(&own, path, &[]).await.body["content"].clone();
    assert_eq!(there["day"], 1, "{there}");
    assert_eq!(there["price"], "2026-01-01");
    assert_eq!(there["sections"][0]["words"], "Said");
    assert!(there["sections"][0].get("text").is_none());
    assert_eq!(site.ask(&live, path, &[]).await.body["content"], before);
    for (key, query, found) in [
        (&own, "where.day=1&sort=day", 1),
        (&own, "where.day.from=2", 0),
        (&own, "where.price.from=2026-01-01&sort=-price", 1),
        (&live, "where.price=1&sort=price", 1),
        (&live, "where.price.from=2", 0),
        (&live, "where.day.to=2026-01-01&sort=-day", 1),
    ] {
        let list = format!("/content/article?{query}");
        let answer = site.ask(key, &list, &[]).await;
        assert_eq!(answer.body["total"], found, "{query} {answer:?}");
    }
    let old_name = "/content/article?where.headline=First";
    expect(&site.ask(&own, old_name, &[]).await, 422, "invalid_fields");
    let some = site.ask(&own, &format!("{path}?fields=name"), &[]).await;
    assert_eq!(some.body["content"], json!({ "name": "First" }));

    // The same document again is no new version, and one with the old names is refused.
    let document = format!("/entries/{entry}/document");
    let save = |number: i32, document: &Value| json!({ "language": "en", "number": number, "document": document });
    let same = site.post(&document, save(1, &renamed)).await;
    assert_eq!(same.body["number"], 1, "{same:?}");
    let old = site.post(&document, save(1, &first)).await;
    expect(&old, 422, "invalid_content");

    // What was written after the change goes to production under its own names.
    let mut second = renamed.clone();
    second["day"] = json!(2);
    second["sections"][0]["words"] = json!("Said again");
    site.save(&entry, "en", 1, second.clone()).await;
    site.publish(&entry, "en", 2).await;
    let there = site.ask(&live, path, &[]).await.body["content"].clone();
    assert_eq!(there["price"], 2, "{there}");
    assert_eq!(there["day"], "2026-01-01");
    assert_eq!(there["sections"][0]["text"], "Said again");
    let stored = "select count(*) from entry_versions v join published_documents p on p.document = v.document and v.number = 2
        where v.document ->> 'price' = '2' and v.document #>> '{sections,0,text}' = 'Said again'";
    assert_eq!(site.test.really(stored).await, 1);

    // A problem names the field as editors know it now.
    let empty = json!({ "link": "first" });
    site.save(&entry, "en", 2, empty).await;
    let body = json!({ "environment": "production", "language": "en", "number": 3 });
    let refused = site.post(&format!("/entries/{entry}/publish"), body).await;
    assert_eq!(refused.status, 422, "{refused:?}");
    assert_eq!(
        refused.body["error"]["problems"],
        json!([{ "path": "name", "problem": "required" }])
    );

    // A new field with a name that was free again does not get the values of the renamed one.
    let types = site.get("/types").await.body;
    let types = types["types"].as_array().unwrap();
    let article = types.iter().find(|of| of["key"] == "article").unwrap();
    let article = text(&article["id"]);
    site.field(&article, "address", json!({ "kind": "text" }), false)
        .await;
    let there = site.ask(&own, path, &[]).await.body["content"].clone();
    assert!(there.get("address").is_none(), "{there}");
    let slot = "select count(*) from content_fields where key = 'address' and slot = 'address_2'";
    assert_eq!(site.test.really(slot).await, 1);

    // An address that was renamed still comes back with its entry.
    for environment in ["production", "development"] {
        site.unpublish(environment, &entry, "en").await;
    }
    let gone = site
        .write("DELETE", &format!("/entries/{entry}"), json!({}))
        .await;
    assert_eq!(gone.status, 200, "{gone:?}");
    let back = site
        .post(&format!("/entries/{entry}/restore"), json!({}))
        .await;
    assert_eq!(back.status, 200, "{back:?}");
    let kept = "select count(*) from entry_languages where slug = 'first'";
    assert_eq!(site.test.really(kept).await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_release_brings_new_names_without_touching_entries() {
    let mut site = Site::new().await;
    let live = site.key.clone();
    let document = json!({ "headline": "First", "address": "first", "price": 1 });
    let entry = site.article(document).await;
    site.publish(&entry, "en", 1).await;
    let rename = "update content_fields set key = 'cost' where key = 'price' returning 1";
    site.test.as_owner(rename).await;
    let base = site.base.clone();
    let production = site.owner.environment(&base, "production").await;
    let found = format!("/environments/{production}/promotions?from=development");
    let found = site.get(&found).await.body;
    assert_eq!(
        found["types"][0]["changes"],
        json!([{ "name": "price", "change": "renamed", "required": false, "old_key": "price", "new_key": "cost" }]),
        "{found}"
    );
    let stored = "select count(*) from published_documents where document ->> 'price' = '1'";
    assert_eq!(site.test.really(stored).await, 1);
    site.release_types().await;
    assert_eq!(site.test.really(stored).await, 1);
    let there = site.ask(&live, "/content/article/first", &[]).await;
    assert_eq!(there.body["content"]["cost"], 1, "{there:?}");
    assert!(there.body["content"].get("price").is_none());
    let list = site.ask(&live, "/content/article?where.cost=1", &[]).await;
    assert_eq!(list.body["total"], 1, "{list:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn websites_get_the_same_answers_after_the_update() {
    use sqlx::{Connection, Row};
    let mut site = Site::new().await;
    let own = site.new_key("secret", "development", false).await;
    let live = site.key.clone();
    let quote = json!({ "_type": "quote", "_key": "q", "text": "Said" });
    let mut entries = Vec::new();
    for number in 1..4 {
        let document = json!({ "headline": format!("Story {number}"), "address": format!("story-{number}"), "price": number,
            "day": "2026-01-01", "tags": ["new"], "related": entries, "sections": [quote] });
        let entry = site.article(document).await;
        site.publish_to("development", &entry, "en", 1).await;
        site.publish(&entry, "en", 1).await;
        entries.push(entry);
    }
    // Development goes on without a field, so its types differ from the copy in production.
    let types = site.get("/types").await.body;
    let fields = types["types"][0]["fields"].as_array().unwrap();
    let day = fields.iter().find(|field| field["key"] == "day").unwrap();
    let retired = format!("/fields/{}/retire", text(&day["id"]));
    assert_eq!(site.post(&retired, json!({})).await.status, 200);

    let questions = [
        "/content/article?sort=-price",
        "/content/article?where.price.from=2&fields=headline,price",
        "/content/article?where.tags=new&sort=headline",
        "/content/article/story-3?include=1",
    ];
    let mut before = Vec::new();
    for key in [&own, &live] {
        for path in questions {
            let answer = site.ask(key, path, &[]).await;
            assert_eq!(answer.status, 200, "{answer:?}");
            before.push(answer.body);
        }
    }

    let (name, owner_url) = Test::before(18).await;
    site.test.copy_to(&name).await;
    let mut owner = sqlx::PgConnection::connect(&owner_url).await.unwrap();
    // A copy from before knows nothing of slots, and no role had a right of its own for publishing types.
    sqlx::raw_sql(
        "alter table role_permissions no force row level security;
         delete from role_permissions where permission = 'types.publish';
         alter table role_permissions force row level security;
         alter table environment_types no force row level security;
         update environment_types set types = (select jsonb_agg(of - 'slots') from jsonb_array_elements(types) of);
         alter table environment_types force row level security;",
    )
    .execute(&mut owner)
    .await
    .unwrap();
    rushwork::database::migrate(&owner_url.clone().into())
        .await
        .unwrap();
    site.test = Test::on(name, owner_url, &[]).await;
    site.owner = site.test.browser();
    let copies = "select count(*) from environment_types where types::text like '%slot%'";
    assert_eq!(site.test.really(copies).await, 0);
    let given = "select count(*) filter (where permission = 'types.publish') * 100 + count(*) filter (where permission = 'types.manage') from role_permissions";
    assert_eq!(
        site.test.really(given).await,
        202,
        "two roles had the first"
    );
    let mut after = Vec::new();
    for key in [&own, &live] {
        for path in questions {
            after.push(site.ask(key, path, &[]).await.body);
        }
    }
    assert_eq!(before, after);

    let kept = "select t.key, t.version, jsonb_array_length(v.definition -> 'fields'), v.hash = sha256(convert_to(v.definition::text, 'UTF8')),
            (select count(*) from content_fields f where f.type_id = t.id and f.slot = f.key)
         from content_types t join type_versions v on v.type_id = t.id order by 1";
    let kept: Vec<(String, i32, i32, bool, i64)> = site
        .test
        .as_owner(kept)
        .await
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3), row.get(4)))
        .collect();
    let first = |key: &str, fields: i32| (key.to_owned(), 1, fields, true, i64::from(fields));
    assert_eq!(kept, [first("article", 8), first("quote", 2)]);
    let open = "select count(*) from pg_class where relnamespace = 'public'::regnamespace and relrowsecurity and not relforcerowsecurity";
    assert_eq!(site.test.really(open).await, 0);
}

const SECRET: &str = "Costs us 11 euros";

impl Site {
    /// Returns the ID of a file that is ready.
    async fn picture(&mut self, name: &str) -> String {
        let id = uuid::Uuid::now_v7();
        sqlx::query(
            "insert into media (project_id, id, name, file_name, folder, state, bytes, kind, content_type, extension, width, height, sizes, descriptions, visibility)
             select id, $1, $2, $2, repeat('a', 32), 'ready', 5, 'image', 'image/jpeg', 'jpg', 900, 600, '{320}', '{}', 'public' from projects",
        )
        .bind(id)
        .bind(name)
        .execute(&mut self.test.admin().await)
        .await
        .unwrap();
        id.to_string()
    }

    /// Articles with a note, an owner and a contract that websites must not see, also inside a quote.
    async fn with_private_fields(&mut self) -> (String, String) {
        let private = json!({ "private": true });
        let article = text(&self.type_of("article").await["id"]);
        let quote = text(&self.type_of("quote").await["id"]);
        for (of, key, shape) in [
            (&article, "note", json!({ "kind": "text" })),
            (
                &article,
                "owner",
                json!({ "kind": "reference", "types": ["article"] }),
            ),
            (
                &article,
                "contract",
                json!({ "kind": "media", "kinds": ["image"] }),
            ),
            (&quote, "source", json!({ "kind": "text" })),
        ] {
            let body = json!({ "key": key, "name": key, "shape": shape, "settings": private });
            let answer = self.post(&format!("/types/{of}/fields"), body).await;
            assert_eq!(answer.status, 201, "{answer:?}");
        }
        self.release_types().await;
        let contract = self.picture("contract").await;
        let owner = self
            .article(json!({ "headline": "Owner", "address": "owner" }))
            .await;
        self.publish(&owner, "en", 1).await;
        let entry = self
            .article(json!({ "headline": "Lamp", "address": "lamp", "note": SECRET, "owner": owner, "contract": contract,
                             "sections": [{ "_type": "quote", "_key": "a", "text": "Said", "source": SECRET }] }))
            .await;
        self.publish(&entry, "en", 1).await;
        (entry, contract)
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_private_field_cannot_be_asked_for() {
    let mut site = Site::new().await;
    let (entry, contract) = site.with_private_fields().await;
    let drafts = site.new_key("secret", "production", true).await;
    let development = site.new_key("secret", "development", false).await;
    for key in [site.key.clone(), drafts, development] {
        for path in [
            "/content/article",
            "/content/article/lamp",
            "/content/article/lamp?include=3",
            "/content/article?where.headline=Lamp&sort=headline",
        ] {
            let answer = site.ask(&key, path, &[]).await;
            assert_eq!(answer.status, 200, "{answer:?}");
            for hidden in [SECRET, "note", "owner\":", "contract", "source", &contract] {
                assert!(!answer.text.contains(hidden), "{path} {hidden} {answer:?}");
            }
        }
        // A private field gets the answer of one that never was, letter for letter.
        for question in [
            "fields={}",
            "sort={}",
            "sort=-{}",
            "where.{}=x",
            "where.{}.from=a",
            "fields=headline,{}",
        ] {
            let mut answers = Vec::new();
            for name in ["note", "nothing"] {
                let path = format!("/content/article?{}", question.replace("{}", name));
                let answer = site.ask(&key, &path, &[]).await;
                expect(&answer, 422, "invalid_fields");
                answers.push(answer.body["error"]["fields"].clone());
            }
            assert_eq!(answers[0], answers[1], "{question}");
        }
    }
    // The copies for websites never held it, and neither do the tables beside them.
    for sql in [
        "select count(*) from published_documents where document::text like '%Costs us%' or document ? 'contract'",
        "select count(*) from published_media",
    ] {
        assert_eq!(site.test.really(sql).await, 0, "{sql}");
    }
    // Everyone who may read content still has it.
    let path = format!("/entries/{entry}/document?language=en");
    assert_eq!(site.get(&path).await.body["document"]["note"], SECRET);
    let schema = text(&site.type_of("article").await["id"]);
    let schema = site.get(&format!("/types/{schema}/schema")).await;
    assert_eq!(schema.status, 200, "{schema:?}");
    assert!(schema.text.contains("headline") && !schema.text.contains("contract"));
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_included_entry_hides_private_fields() {
    let mut site = Site::new().await;
    let (lamp, contract) = site.with_private_fields().await;
    let shelf = site
        .article(json!({ "headline": "Shelf", "address": "shelf", "related": [lamp],
                         "sections": [{ "_type": "quote", "_key": "b", "text": "See", "about": lamp, "source": SECRET }] }))
        .await;
    site.publish(&shelf, "en", 1).await;
    let drafts = site.new_key("secret", "production", true).await;
    for key in [site.key.clone(), drafts] {
        let answer = site
            .ask(&key, "/content/article/shelf?include=3", &[])
            .await;
        let content = &answer.body["content"];
        assert_eq!(content["related"][0]["content"]["headline"], "Lamp");
        assert_eq!(
            content["sections"][0]["about"]["content"]["headline"],
            "Lamp"
        );
        for hidden in [SECRET, "\"note", "\"source", &contract] {
            assert!(!answer.text.contains(hidden), "{hidden} {answer:?}");
        }
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_old_copy_shows_no_private_value() {
    let mut site = Site::new().await;
    let picture = site.picture("harbour").await;
    let entry = site
        .article(json!({ "headline": "Lamp", "address": "lamp", "price": 7, "picture": picture }))
        .await;
    site.publish(&entry, "en", 1).await;
    site.publish_to("development", &entry, "en", 1).await;
    let development = site.new_key("secret", "development", false).await;
    let live = site.key.clone();
    let file = format!("/media/{picture}");
    for key in [&live, &development] {
        let answer = site.ask(key, "/content/article/lamp", &[]).await;
        assert_eq!(answer.body["content"]["price"], 7);
        assert_eq!(site.ask(key, &file, &[]).await.status, 200);
    }
    for key in ["price", "picture"] {
        let answer = site.set("article", key, json!({ "private": true })).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }
    // The copies are the same as before. Development hides them at once, production with the release.
    let answer = site.ask(&development, "/content/article/lamp", &[]).await;
    assert_eq!(
        answer.body["content"],
        json!({ "headline": "Lamp", "address": "lamp" })
    );
    expect(&site.ask(&development, &file, &[]).await, 404, "not_found");
    let answer = site.ask(&live, "/content/article/lamp", &[]).await;
    assert_eq!(answer.body["content"]["price"], 7);
    site.release_types().await;
    let answer = site.ask(&live, "/content/article/lamp", &[]).await;
    assert_eq!(
        answer.body["content"],
        json!({ "headline": "Lamp", "address": "lamp" })
    );
    expect(&site.ask(&live, &file, &[]).await, 404, "not_found");
    let found = site.ask(&live, "/content/article?where.price=7", &[]).await;
    expect(&found, 422, "invalid_fields");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_private_file_is_not_found() {
    let mut site = Site::new().await;
    let (entry, contract) = site.with_private_fields().await;
    let drafts = site.new_key("secret", "production", true).await;
    let path = format!("/media/{contract}");
    for key in [site.key.clone(), drafts.clone()] {
        expect(&site.ask(&key, &path, &[]).await, 404, "not_found");
    }
    // The same file in a field that everyone sees.
    let document =
        json!({ "headline": "Lamp", "address": "lamp", "contract": contract, "picture": contract });
    site.save(&entry, "en", 1, document).await;
    assert_eq!(site.ask(&drafts, &path, &[]).await.status, 200);
    let live = site.key.clone();
    expect(&site.ask(&live, &path, &[]).await, 404, "not_found");
    site.publish(&entry, "en", 2).await;
    assert_eq!(site.ask(&live, &path, &[]).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_field_that_is_not_needed_is_not_shown() {
    let mut site = Site::new().await;
    let article = text(&site.type_of("article").await["id"]);
    site.field(&article, "on_sale", json!({ "kind": "yes_no" }), false)
        .await;
    let body = json!({ "key": "sale_price", "name": "Sale price", "required": true,
        "shape": { "kind": "decimal", "places": 2 }, "settings": { "unit": "KES", "visible_when": { "field": "on_sale", "is": true } } });
    let answer = site.post(&format!("/types/{article}/fields"), body).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    site.release_types().await;
    let entry = site
        .article(json!({ "headline": "Lamp", "address": "lamp", "sale_price": "19.9" }))
        .await;
    site.publish(&entry, "en", 1).await;
    let drafts = site.new_key("secret", "production", true).await;
    for key in [site.key.clone(), drafts.clone()] {
        let answer = site.ask(&key, "/content/article/lamp", &[]).await;
        assert!(
            answer.body["content"].get("sale_price").is_none(),
            "{answer:?}"
        );
    }
    let path = format!("/entries/{entry}/document?language=en");
    let kept = site.get(&path).await.body["document"]["sale_price"].clone();
    assert_eq!(kept, "19.90", "the draft keeps what was written");

    let on = json!({ "headline": "Lamp", "address": "lamp", "on_sale": true });
    site.save(&entry, "en", 1, on).await;
    let refused = site.publish_to("production", &entry, "en", 2).await;
    expect(&refused, 422, "invalid_content");
    let on =
        json!({ "headline": "Lamp", "address": "lamp", "on_sale": true, "sale_price": "19.9" });
    site.save(&entry, "en", 2, on).await;
    site.publish(&entry, "en", 3).await;
    let answer = site.read("/content/article?where.sale_price=19.900").await;
    assert_eq!(answer.body["entries"][0]["content"]["sale_price"], "19.90");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_picture_block_follows_its_field() {
    let mut site = Site::new().await;
    let article = text(&site.type_of("article").await["id"]);
    for (key, form) in [("body", "blocks"), ("page", "html"), ("secret", "blocks")] {
        let shape =
            json!({ "kind": "rich_text", "form": form, "blocks": ["image", "header", "table"] });
        let settings = json!({ "private": key == "secret" });
        let body = json!({ "key": key, "name": key, "shape": shape, "settings": settings });
        let answer = site.post(&format!("/types/{article}/fields"), body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
    }
    site.field(&article, "old", json!({ "kind": "rich_text" }), false)
        .await;
    site.release_types().await;
    let (shown, hidden) = (
        site.picture("harbour").await,
        site.picture("contract").await,
    );
    let with = |file: &str| {
        json!({ "blocks": [
            { "id": "p1", "type": "paragraph", "data": { "text": [{ "text": "<b>a</b>", "italic": true }] } },
            { "id": "i1", "type": "image", "data": { "media": file, "caption": [{ "text": "Boats" }] } },
        ] })
    };
    let old = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Hello" }] }] });
    let entry = site
        .article(json!({ "headline": "Lamp", "address": "lamp", "body": with(&shown), "page": with(&shown),
                         "secret": with(&hidden), "old": old }))
        .await;
    site.publish(&entry, "en", 1).await;
    let answer = site.read("/content/article/lamp").await;
    let content = &answer.body["content"];
    let body = &content["body"]["blocks"];
    assert_eq!(
        body[0]["data"]["text"],
        json!([{ "text": "<b>a</b>", "italic": true }])
    );
    assert_eq!(body[1]["data"]["file"]["id"], shown);
    assert!(text(&body[1]["data"]["file"]["url"]).starts_with("https://media.example.com/files/"));
    assert!(body[1]["data"].get("media").is_none());
    let page = &content["page"]["blocks"];
    assert_eq!(page[0]["data"]["text"], "<i>&lt;b&gt;a&lt;/b&gt;</i>");
    assert_eq!(
        (&page[1]["data"]["caption"], &page[1]["data"]["file"]["id"]),
        (&json!("Boats"), &json!(shown))
    );
    assert_eq!(content["old"], old, "as websites know it");
    assert!(!answer.text.contains(&hidden) && !answer.text.contains("secret"));
    assert_eq!(site.read(&format!("/media/{shown}")).await.status, 200);
    expect(
        &site.read(&format!("/media/{hidden}")).await,
        404,
        "not_found",
    );

    // A picture in a text is in use, so nobody deletes the file.
    let refused = site
        .write("DELETE", &format!("/media/{hidden}"), json!({}))
        .await;
    expect(&refused, 409, "in_use");
    let gone = json!({ "headline": "Lamp", "address": "lamp", "body": with("00000000-0000-0000-0000-000000000001") });
    let body = json!({ "language": "en", "number": 1, "document": gone });
    let refused = site.post(&format!("/entries/{entry}/document"), body).await;
    expect(&refused, 422, "invalid_content");
    assert_eq!(
        refused.body["error"]["problems"],
        json!([{ "path": "body/i1", "problem": "unknown_file" }])
    );
}

impl Site {
    /// Gives a field of the articles another shape, through a draft as the builder does.
    async fn reshape(&mut self, key: &str, shape: Value) {
        let of = self.type_of("article").await;
        let mut fields = of["fields"].clone();
        for field in fields.as_array_mut().unwrap() {
            field.as_object_mut().unwrap().remove("retired_at");
            if field["key"] == key {
                field["shape"] = shape.clone();
            }
        }
        let path = format!("/types/{}", text(&of["id"]));
        let draft = json!({ "revision": 0, "based_on": of["version"], "fields": fields });
        let saved = self.write("PUT", &format!("{path}/draft"), draft).await;
        assert_eq!(saved.status, 200, "{saved:?}");
        let review = self
            .post(&format!("{path}/draft/check"), json!({}))
            .await
            .body;
        let body = json!({ "revision": review["revision"], "seen": review["seen"] });
        let done = self.post(&format!("{path}/publish"), body).await;
        assert_eq!(done.status, 200, "{done:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn websites_get_values_of_the_new_kind() {
    let mut site = Site::new().await;
    let own = site.new_key("secret", "development", false).await;
    let live = site.key.clone();
    for (name, price) in [("fits", json!(10)), ("long", json!(12.505))] {
        let entry = json!({ "headline": name, "address": name, "price": price });
        let entry = site.article(entry).await;
        site.publish(&entry, "en", 1).await;
    }
    site.reshape("price", json!({ "kind": "decimal", "places": 2 }))
        .await;

    // Production keeps the earlier kind until its release, and filters by it as before.
    let price = |answer: &Answer| answer.body["content"].get("price").cloned();
    let there = site.ask(&live, "/content/article/fits", &[]).await;
    assert_eq!(price(&there), Some(json!(10)));
    assert_eq!(site.headlines(&live, "where.price=10").await, ["fits"]);
    let here = site.ask(&own, "/content/article/fits", &[]).await;
    assert_eq!(price(&here), Some(json!("10.00")));

    site.release_types().await;
    let there = site.ask(&live, "/content/article/fits", &[]).await;
    assert_eq!(price(&there), Some(json!("10.00")));
    // A value that does not fit is not there, and no word says so.
    let there = site.ask(&live, "/content/article/long", &[]).await;
    assert!(
        matches!(price(&there), None | Some(Value::Null)),
        "{there:?}"
    );
    assert!(!there.text.contains("12.505"), "{there:?}");
    for query in ["where.price=10.00", "where.price.from=1"] {
        let path = format!("/content/article?{query}");
        expect(&site.ask(&live, &path, &[]).await, 409, "filter_not_ready");
    }
    assert_eq!(
        site.headlines(&live, "sort=headline").await,
        ["fits", "long"]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn references_know_their_field_after_the_update() {
    let mut site = Site::new().await;
    let one = site
        .article(json!({ "headline": "One", "address": "one" }))
        .await;
    let two = site
        .article(json!({ "headline": "Two", "address": "two" }))
        .await;
    let quote = json!({ "_type": "quote", "_key": "q", "text": "Said", "about": one });
    let all =
        json!({ "headline": "All", "address": "all", "related": [two, one], "sections": [quote] });
    let all = site.article(all).await;
    // The same field, the same targets, each as often as the text names them.
    let pointing = "select f.key || ' ' || r.target_id || ' ' || r.language from entry_references r
         left join content_fields f on f.project_id = r.project_id and f.id = r.field_id order by 1";
    let read = async |test: &Test| -> Vec<Option<String>> {
        let rows = test.as_owner(pointing).await;
        rows.iter().map(|row| row.get(0)).collect()
    };
    let before = read(&site.test).await;
    assert_eq!(before.len(), 3, "{before:?}");

    let (name, owner_url) = Test::before(22).await;
    // The older table has one row for each target, whatever fields name it.
    let mut twice = site.test.admin().await;
    sqlx::query(
        "delete from entry_references r using entry_references n
         where n.entry_id = r.entry_id and n.language = r.language and n.target_id = r.target_id and n.position < r.position",
    )
    .execute(&mut twice)
    .await
    .unwrap();
    site.test.copy_to(&name).await;
    rushwork::database::migrate(&owner_url.clone().into())
        .await
        .unwrap();
    site.test = Test::on(name, owner_url, &[]).await;
    site.owner = site.test.browser();
    let after = read(&site.test).await;
    assert_eq!(before, after, "{all}");
    let open = "select count(*) from pg_class where relnamespace = 'public'::regnamespace and relrowsecurity and not relforcerowsecurity";
    assert_eq!(site.test.really(open).await, 0);
}

/// Questions that a website may ask, with and without an index.
const QUESTIONS: [&str; 22] = [
    "where.price=5",
    "where.price.from=5",
    "where.price.to=5&sort=price",
    "where.price.from=2&where.price.to=8&sort=-price",
    "where.price=-0",
    "where.price=5.0",
    "where.headline=Entry%203",
    "where.headline.from=Entry%203&where.headline.to=Entry%207",
    "where.headline=entry%203",
    "where.day=2026-03-04",
    "where.day.from=2026-03-04&sort=-day",
    "where.day.to=2026-03-06&where.price.from=3",
    "where.tags=new",
    "where.tags=old&where.price=5",
    "where.address=entry-4",
    "sort=price",
    "sort=-price&per_page=3&page=2",
    "sort=headline",
    "sort=-day",
    "language=de&where.price=5",
    "language=de&where.headline=Eintrag%203",
    "language=de&where.price.from=3&sort=-headline",
];

impl Site {
    async fn all_answers(&mut self, key: &str) -> Vec<String> {
        let mut answers = Vec::new();
        for question in QUESTIONS {
            let path = format!("/content/article?{question}");
            let answer = self.ask(key, &path, &[]).await;
            assert_eq!(answer.status, 200, "{question}: {answer:?}");
            answers.push(answer.text);
        }
        answers
    }

    /// Asks for an index of these fields, without letting the worker prepare it.
    async fn index(&mut self, keys: &[&str]) {
        for key in keys {
            let answer = self.set("article", key, json!({ "filter": true })).await;
            assert_eq!(answer.status, 200, "{key}: {answer:?}");
        }
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_index_finds_what_was_found_without_it() {
    let mut site = Site::new().await;
    let german = json!({ "code": "de" });
    assert_eq!(site.post("/languages", german).await.status, 201);
    for number in 0..12 {
        let mut document =
            json!({ "headline": format!("Entry {number}"), "address": format!("entry-{number}") });
        if number % 4 != 0 {
            document["price"] = json!(number % 7);
            document["day"] = json!(format!("2026-03-{:02}", number + 1));
        }
        if number % 3 == 0 {
            document["tags"] = json!(["new", "old"]);
        }
        if number == 8 {
            document["price"] = json!(0);
        }
        let entry = site.article(document.clone()).await;
        site.publish(&entry, "en", 1).await;
        if number % 2 == 1 {
            let german = json!({ "headline": format!("Eintrag {number}"), "address": format!("eintrag-{number}") });
            site.save(&entry, "de", 0, german).await;
            site.publish(&entry, "de", 1).await;
        }
        // Drafts and development have a later price, and production keeps the first one.
        if number % 5 == 0 {
            document["price"] = json!(100 + number);
            site.save(&entry, "en", 1, document).await;
            if number == 10 {
                let answer = site.publish_to("development", &entry, "en", 2).await;
                assert_eq!(answer.status, 200, "{answer:?}");
            }
        }
    }
    let live = site.key.clone();
    let development = site.new_key("secret", "development", false).await;
    let drafts = site.new_key("secret", "development", true).await;
    let mut before = Vec::new();
    for key in [&live, &development, &drafts] {
        before.push(site.all_answers(key).await);
    }
    let later = "where.price=105";
    assert_eq!(site.headlines(&drafts, later).await, ["Entry 5"]);

    site.index(&["price", "day", "headline", "tags", "address"])
        .await;
    // Until the index is ready nothing changes for websites.
    assert_eq!(site.all_answers(&development).await, before[1]);
    site.test.send_mail().await;
    site.release_types().await;
    assert_eq!(site.all_answers(&live).await, before[0]);
    site.test.send_mail().await;
    let ready = "select count(*) from field_indexes where state = 'ready' and rule = 'filter'";
    assert_eq!(site.test.really(ready).await, 10);
    for (key, before) in [&live, &development, &drafts].into_iter().zip(&before) {
        let after = site.all_answers(key).await;
        for ((question, before), after) in QUESTIONS.iter().zip(before).zip(&after) {
            assert_eq!(before, after, "{question}");
        }
    }

    // What is saved and published from now on is found as well.
    let entry = site
        .article(json!({ "headline": "Later", "address": "later", "price": 77 }))
        .await;
    assert_eq!(site.headlines(&drafts, "where.price=77").await, ["Later"]);
    assert!(site.headlines(&live, "where.price=77").await.is_empty());
    site.publish(&entry, "en", 1).await;
    assert_eq!(site.headlines(&live, "where.price=77").await, ["Later"]);
    assert_eq!(
        site.headlines(&development, "where.price=77").await,
        ["Later"]
    );
    site.unpublish("production", &entry, "en").await;
    assert!(site.headlines(&live, "where.price=77").await.is_empty());

    // Staging starts with the types of production, and with its filters.
    let staging = site.post("/environments", json!({})).await;
    assert_eq!(staging.status, 201, "{staging:?}");
    site.test.send_mail().await;
    assert_eq!(site.test.really(ready).await, 15);
    let staging = site.new_key("secret", "staging", false).await;
    assert_eq!(site.all_answers(&staging).await, before[0]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_filter_is_asked_for_and_then_prepared() {
    let mut site = Site::new().await;
    let article = text(&site.type_of("article").await["id"]);
    let weight = json!({ "kind": "decimal", "places": 2 });
    site.field(&article, "weight", weight, false).await;
    for (number, weight) in ["10.5", "9.25", "-3.00"].into_iter().enumerate() {
        let document = json!({ "headline": weight, "address": format!("entry-{number}"), "weight": weight, "price": number });
        let entry = site.article(document).await;
        let answer = site.publish_to("development", &entry, "en", 1).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }
    let key = site.new_key("secret", "development", false).await;
    let by_weight = "/content/article?sort=weight";
    expect(&site.ask(&key, by_weight, &[]).await, 422, "invalid_fields");
    site.index(&["weight"]).await;
    expect(
        &site.ask(&key, by_weight, &[]).await,
        409,
        "filter_not_ready",
    );
    site.test.send_mail().await;
    assert_eq!(
        site.headlines(&key, "sort=weight").await,
        ["-3.00", "9.25", "10.5"]
    );
    assert_eq!(
        site.headlines(&key, "where.weight.from=9.250&sort=-weight")
            .await,
        ["10.5", "9.25"]
    );
    assert_eq!(site.headlines(&key, "where.weight=-3").await, ["-3.00"]);

    // Another kind reads the same values anew.
    let mut draft = json!({ "revision": 0 });
    let of = site.type_of("article").await;
    let mut fields = of["fields"].clone();
    for field in fields.as_array_mut().unwrap() {
        field.as_object_mut().unwrap().remove("retired_at");
        field["retired"] = json!(false);
        if field["key"] == "price" {
            field["shape"] = json!({ "kind": "text" });
            field["settings"] = json!({ "filter": true });
        }
    }
    draft["based_on"] = of["version"].clone();
    draft["fields"] = fields;
    let path = format!("/types/{article}/draft");
    let saved = site.write("PUT", &path, draft).await;
    assert_eq!(saved.status, 200, "{saved:?}");
    let review = site.post(&format!("{path}/check"), json!({})).await.body;
    let body = json!({ "revision": review["revision"], "seen": review["seen"] });
    let published = site.post(&format!("/types/{article}/publish"), body).await;
    assert_eq!(published.status, 200, "{published:?}");
    expect(
        &site.ask(&key, "/content/article?where.price=1", &[]).await,
        409,
        "filter_not_ready",
    );
    site.test.send_mail().await;
    assert_eq!(site.headlines(&key, "where.price=1").await, ["9.25"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_private_value_is_never_kept_for_websites() {
    let mut site = Site::new().await;
    let entry = site
        .article(json!({ "headline": "One", "address": "one", "price": 4711 }))
        .await;
    site.index(&["price", "headline"]).await;
    site.release_types().await;
    site.test.send_mail().await;
    site.publish(&entry, "en", 1).await;
    let kept = "select count(*) from published_values where number = 4711";
    assert_eq!(site.test.really(kept).await, 2);
    // Private and filter do not go together, and private wins at once.
    let both = json!({ "private": true, "filter": true });
    expect(
        &site.set("article", "price", both).await,
        422,
        "invalid_fields",
    );
    let answer = site
        .set("article", "price", json!({ "private": true }))
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(site.test.really(kept).await, 1);
    let own = "select count(*) from entry_values where number = 4711";
    assert_eq!(site.test.really(own).await, 0);
    site.release_types().await;
    assert_eq!(site.test.really(kept).await, 0);
    site.publish(&entry, "en", 1).await;
    assert_eq!(site.test.really(kept).await, 0);
    let private = site.read("/content/article?where.price=4711").await;
    let unknown = site.read("/content/article?where.nothing=4711").await;
    expect(&private, 422, "invalid_fields");
    assert_eq!(
        private.body["error"]["fields"],
        unknown.body["error"]["fields"]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_filter_is_never_sql() {
    let mut site = Site::new().await;
    for (number, headline) in ["One", "Two"].into_iter().enumerate() {
        let document =
            json!({ "headline": headline, "address": format!("entry-{number}"), "price": number });
        let entry = site.article(document).await;
        site.publish(&entry, "en", 1).await;
    }
    site.index(&["headline", "price"]).await;
    site.release_types().await;
    site.test.send_mail().await;
    let key = site.key.clone();
    for attack in [
        "%27%20or%20%271%27=%271",
        "One%27;drop%20table%20published_values;--",
        "%27)%20or%20true%20--",
        "%25",
        "O_e",
        "null",
        "$1",
        "{One}",
        "%5C",
    ] {
        for end in ["", ".from", ".to"] {
            let path = format!("/content/article?where.headline{end}={attack}");
            let answer = site.ask(&key, &path, &[]).await;
            assert_eq!(answer.status, 200, "{path}: {answer:?}");
            if end.is_empty() {
                assert_eq!(answer.body["total"], 0, "{path}: {answer:?}");
            }
        }
    }
    for query in [
        "where.price=1%20or%201=1",
        "where.headline%27=1",
        "where.price.from%20or%20true=1",
        "sort=price;select%201",
        "sort=price%20desc",
        "where.price=NaN",
        "where.price=1e999",
    ] {
        let answer = site
            .ask(&key, &format!("/content/article?{query}"), &[])
            .await;
        expect(&answer, 422, "invalid_fields");
    }
    assert_eq!(site.headlines(&key, "sort=price").await, ["One", "Two"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn fifty_thousand_entries_are_found_by_the_index() {
    let mut site = Site::new().await;
    let entry = site
        .article(json!({ "headline": "First", "address": "first", "price": 0.5 }))
        .await;
    site.publish(&entry, "en", 1).await;
    site.index(&["headline", "price"]).await;
    site.release_types().await;
    site.test.send_mail().await;
    let mut admin = site.test.admin().await;
    for sql in [
        // The copies are right by themselves, and checking 200,000 references takes minutes.
        "set session_replication_role = replica",
        "create temp table more as select n, gen_random_uuid() as id from generate_series(1, 50000) n",
        "insert into entries select r.* from entries e, more m, jsonb_populate_record(e, jsonb_build_object('id', m.id)) r",
        "insert into published_documents select r.* from published_documents p, more m,
         jsonb_populate_record(p, jsonb_build_object('entry_id', m.id, 'slug', 'more-' || n,
             'document', p.document || jsonb_build_object('headline', 'More ' || n, 'address', 'more-' || n, 'price', n))) r",
        "insert into published_values (project_id, environment_id, field_id, source_id, entry_id, language, position, exact, words, number)
         select v.project_id, v.environment_id, v.field_id, v.source_id, m.id, v.language, 1,
                substr(encode(sha256(convert_to(case when v.words is null then n::text else 'More ' || n end, 'utf8')), 'hex'), 1, 32)::uuid,
                case when v.words is not null then 'More ' || n end, case when v.number is not null then n end
         from published_values v, more m",
        "analyze",
    ] {
        sqlx::query(sql).execute(&mut admin).await.unwrap();
    }
    let copies = "select count(*) from published_documents";
    assert_eq!(site.test.really(copies).await, 50_001);
    site.test.as_owner("select pg_stat_reset()").await;
    let key = site.key.clone();
    for (query, found) in [
        ("where.price=0.5", vec!["First"]),
        ("where.headline=More%2031415", vec!["More 31415"]),
        (
            "where.price.from=49999&sort=-price",
            vec!["More 50000", "More 49999"],
        ),
    ] {
        assert_eq!(site.headlines(&key, query).await, found, "{query}");
    }
    // A connection without work tells what it counted after 10 seconds.
    common::wait(11_000).await;
    let searches = "select sum(idx_scan)::bigint from pg_stat_user_indexes where indexrelname in ('published_values_exact', 'published_values_number')";
    assert!(site.test.really(searches).await > 0, "an index is used");
    // Without one, each of the three opens all of them, and more than once.
    let read = "select (seq_tup_read + coalesce(idx_tup_fetch, 0))::bigint from pg_stat_user_tables where relname = 'published_documents'";
    let read = site.test.really(read).await;
    assert!(read < 1_000, "{read} copies were opened");
}
