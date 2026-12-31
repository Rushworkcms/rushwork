//! Drafts, reviews and versions of content types.
//! Run with: cargo test --test types -- --ignored

mod common;

use axum::http::{Request, header};
use common::{Answer, Browser, Test};
use serde_json::{Value, json};
use sqlx::Row;

const NOBODY: &str = "00000000-0000-0000-0000-000000000000";

struct Site {
    test: Test,
    owner: Browser,
    base: String,
    article: String,
    quote: String,
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

#[track_caller]
fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

/// The field with this key, to change it.
fn of<'a>(draft: &'a mut Value, key: &str) -> &'a mut Value {
    let fields = draft["fields"].as_array_mut().unwrap();
    fields.iter_mut().find(|field| field["key"] == key).unwrap()
}

fn problems(answer: &Answer) -> Vec<(String, String)> {
    let found = answer.body["problems"].as_array().unwrap();
    let pair = |found: &Value| {
        (
            format!("{}/{}", text(&found["key"]), text(&found["setting"])),
            text(&found["problem"]),
        )
    };
    found.iter().map(pair).collect()
}

impl Site {
    /// Articles with a headline, an address, a price and quotes.
    async fn new() -> Self {
        let (test, mut owner) = Test::with_owner().await;
        let project = owner.project("Example site").await;
        let base = format!("/projects/{project}");
        let mut site = Self {
            test,
            owner,
            base,
            article: String::new(),
            quote: String::new(),
        };
        site.quote = site.add_type("component", "quote").await;
        let quote = site.quote.clone();
        site.field(&quote, "words", json!({ "kind": "text" }), false)
            .await;
        site.article = site.add_type("collection", "article").await;
        let article = site.article.clone();
        for (key, shape, localized) in [
            ("headline", json!({ "kind": "text" }), true),
            ("address", json!({ "kind": "slug" }), true),
            ("price", json!({ "kind": "number" }), false),
            (
                "sections",
                json!({ "kind": "blocks", "components": ["quote"] }),
                true,
            ),
        ] {
            site.field(&article, key, shape, localized).await;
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
        let body = json!({ "kind": kind, "key": key, "name": key });
        let answer = self.post("/types", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["id"])
    }

    async fn field(&mut self, of: &str, key: &str, shape: Value, localized: bool) {
        let body = json!({ "key": key, "name": key, "shape": shape, "localized": localized });
        let answer = self.post(&format!("/types/{of}/fields"), body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
    }

    async fn entry(&mut self, document: Value) -> String {
        let body = json!({ "type": "article", "document": document });
        let answer = self.post("/entries", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["id"])
    }

    async fn type_of(&mut self, id: &str) -> Value {
        let types = self.get("/types").await.body["types"].clone();
        let mut types = types.as_array().unwrap().iter();
        types.find(|found| found["id"] == id).unwrap().clone()
    }

    /// What the page of the builder sends before anything is changed.
    async fn opened(&mut self, id: &str) -> Value {
        let found = self.get(&format!("/types/{id}/draft")).await;
        if found.status == 200 {
            return json!({ "revision": found.body["revision"], "based_on": found.body["based_on"], "fields": found.body["fields"] });
        }
        expect(&found, 404, "not_found");
        let of = self.type_of(id).await;
        let mut fields = of["fields"].clone();
        for field in fields.as_array_mut().unwrap() {
            let retired = field.as_object_mut().unwrap().remove("retired_at");
            field["retired"] = json!(retired.is_some_and(|at| at.is_string()));
        }
        json!({ "revision": 0, "based_on": of["version"], "fields": fields })
    }

    async fn save(&mut self, id: &str, draft: &Value) -> Answer {
        self.write("PUT", &format!("/types/{id}/draft"), draft.clone())
            .await
    }

    async fn check(&mut self, id: &str) -> Answer {
        let answer = self
            .post(&format!("/types/{id}/draft/check"), json!({}))
            .await;
        assert_eq!(answer.status, 200, "{answer:?}");
        answer
    }

    async fn try_to_publish(&mut self, id: &str) -> Answer {
        let review = self.check(id).await.body;
        let body = json!({ "revision": review["revision"], "seen": review["seen"] });
        self.post(&format!("/types/{id}/publish"), body).await
    }

    /// Changes the type through a draft, as the builder does.
    async fn change(&mut self, id: &str, change: impl FnOnce(&mut Value)) -> Value {
        let mut draft = self.opened(id).await;
        change(&mut draft);
        let saved = self.save(id, &draft).await;
        assert_eq!(saved.status, 200, "{saved:?}");
        let answer = self.try_to_publish(id).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.body
    }

    async fn publish(&mut self, entry: &str, number: i32) -> Answer {
        self.publish_to("development", entry, number).await
    }

    async fn publish_to(&mut self, environment: &str, entry: &str, number: i32) -> Answer {
        let body = json!({ "language": "en", "environment": environment, "number": number });
        self.post(&format!("/entries/{entry}/publish"), body).await
    }

    async fn document(&mut self, entry: &str) -> Value {
        let path = format!("/entries/{entry}/document?language=en");
        self.get(&path).await.body
    }

    async fn write_document(&mut self, entry: &str, number: i32, document: Value) -> Answer {
        let body = json!({ "language": "en", "number": number, "document": document });
        self.post(&format!("/entries/{entry}/document"), body).await
    }

    async fn release(&mut self) {
        let (test, base) = (&self.test, self.base.clone());
        self.owner.release_types(test, &base, "production").await;
    }

    /// Adds a yes or no that starts with no, and asks to fill it in where it is missing.
    async fn add_filled(&mut self, key: &str) -> Value {
        let article = self.article.clone();
        let mut draft = self.opened(&article).await;
        let new = json!({ "key": key, "name": key, "shape": { "kind": "yes_no" }, "settings": { "default": false } });
        draft["fields"].as_array_mut().unwrap().push(new);
        let mut saved = self.save(&article, &draft).await.body;
        let field = of(&mut saved, key)["id"].clone();
        let review = self.check(&article).await.body;
        let body =
            json!({ "revision": review["revision"], "seen": review["seen"], "fill": [field] });
        let answer = self.post(&format!("/types/{article}/publish"), body).await;
        assert_eq!(answer.status, 200, "{answer:?}");
        answer.body["jobs"][0].clone()
    }

    /// The newest job of the articles.
    async fn job(&mut self) -> Value {
        let article = self.article.clone();
        let jobs = self.get(&format!("/types/{article}/jobs")).await;
        assert_eq!(jobs.status, 200, "{jobs:?}");
        jobs.body["jobs"][0].clone()
    }

    async fn ask_job(&mut self, job: &Value, action: &str) -> Answer {
        let path = format!("/types/{}/jobs/{}/{action}", self.article, text(&job["id"]));
        self.post(&path, json!({})).await
    }

    async fn person(&mut self, email: &str, permissions: &[&str]) -> Browser {
        let mut person = self.test.member(email).await;
        let role = json!({ "name": email, "description": "", "permissions": permissions });
        assert_eq!(self.post("/roles", role).await.status, 201);
        let project = self.base.trim_start_matches("/projects/").to_owned();
        let role = self.owner.role(&project, email).await;
        let body = json!({ "email": email, "role_id": role });
        assert_eq!(self.post("/invitations", body).await.status, 201);
        let token = json!({ "token": self.test.token().await });
        assert_eq!(person.post("/invitations/accept", token).await.status, 200);
        person
    }

    async fn program(&self, token: &str, method: &str, path: &str, body: Value) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{}{path}", self.base))
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        self.test.browser().send(request).await
    }
}

/// Every address of this file, with a body that has the right form.
fn addresses(id: &str) -> Vec<(&'static str, String, Value)> {
    let nothing = json!({});
    vec![
        ("GET", format!("/types/{id}/draft"), nothing.clone()),
        (
            "PUT",
            format!("/types/{id}/draft"),
            json!({ "revision": 0, "based_on": 0, "fields": [] }),
        ),
        (
            "DELETE",
            format!("/types/{id}/draft?revision=1"),
            nothing.clone(),
        ),
        ("POST", format!("/types/{id}/draft/check"), nothing.clone()),
        (
            "POST",
            format!("/types/{id}/draft/from/1"),
            json!({ "revision": 0 }),
        ),
        (
            "POST",
            format!("/types/{id}/publish"),
            json!({ "revision": 1, "seen": "" }),
        ),
        ("GET", format!("/types/{id}/versions"), nothing.clone()),
        ("GET", format!("/types/{id}/versions/1"), nothing.clone()),
        ("GET", format!("/types/{id}/uses"), nothing.clone()),
        ("GET", format!("/types/{id}/jobs"), nothing.clone()),
        (
            "POST",
            format!("/types/{id}/jobs/{NOBODY}/stop"),
            nothing.clone(),
        ),
        (
            "POST",
            format!("/types/{id}/jobs/{NOBODY}/retry"),
            nothing.clone(),
        ),
        ("POST", format!("/types/{id}/archive"), nothing.clone()),
        ("POST", format!("/types/{id}/reopen"), nothing),
    ]
}

async fn ask(
    person: &mut Browser,
    base: &str,
    (method, path, body): (&str, String, Value),
) -> Answer {
    let path = format!("{base}{path}");
    if method == "GET" {
        person.get(&path).await
    } else {
        person.write(method, &path, body).await
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_draft_changes_nothing_until_it_is_published() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let first = site
        .entry(json!({ "headline": "One", "address": "one", "price": 3 }))
        .await;
    site.entry(json!({ "headline": "Two" })).await;
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["key"] = json!("cost");
    of(&mut draft, "cost")["required"] = json!(true);
    of(&mut draft, "headline")["shape"]["longest"] = json!(2);
    let new = json!({ "key": "price", "name": "Price range", "shape": { "kind": "text" }, "settings": { "placeholder": "10 to 20" } });
    draft["fields"].as_array_mut().unwrap().insert(1, new);
    let saved = site.save(&article, &draft).await;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(saved.body["revision"], 1);
    assert_eq!(saved.body["changed_by"], "Site Owner");
    assert_eq!(saved.body["changes"].as_array().unwrap().len(), 3);
    assert!(!saved.body.to_string().contains("slot"));
    let now = site.type_of(&article).await;
    assert_eq!(now["version"], 4);
    assert_eq!(now["fields"].as_array().unwrap().len(), 4);
    let list = site.get("/types").await;
    assert_eq!(list.body["drafts"][0]["type_id"], article.as_str());
    assert_eq!(list.body["drafts"][0]["changes"], 3);

    let review = site.check(&article).await.body;
    assert_eq!(review["number"], 5);
    assert_eq!(review["problems"], json!([]));
    assert_eq!(
        review["changes"][2]["changes"],
        json!(["renamed", "changed"])
    );
    assert_eq!(review["changes"][2]["old_key"], "price");
    assert_eq!(review["environments"][0]["version"], 4);
    let effects = &review["effects"]["types"][0];
    assert_eq!(
        (&effects["key"], &effects["entries"]),
        (&json!("article"), &json!(2))
    );
    let counts = |key: &str| {
        let fields = effects["fields"].as_array().unwrap();
        let field = fields.iter().find(|field| field["key"] == key).unwrap();
        ["holding", "filled", "unfit", "missing", "hidden"]
            .map(|name| field[name].as_i64().unwrap())
    };
    assert_eq!(counts("headline"), [2, 2, 2, 0, 0]);
    assert_eq!(counts("price"), [2, 0, 0, 0, 0]);
    assert_eq!(counts("cost"), [2, 1, 0, 1, 0]);
    let misfits = review["effects"]["misfits"].as_array().unwrap();
    assert_eq!(misfits.len(), 2);
    assert_eq!(misfits[0]["title"], "One");
    assert_eq!(
        (
            &misfits[0]["path"],
            &misfits[0]["problem"],
            &misfits[0]["expected"]
        ),
        (&json!("headline"), &json!("too_long"), &json!(2))
    );

    let published = site.try_to_publish(&article).await;
    assert_eq!(published.status, 200, "{published:?}");
    assert_eq!(published.body["number"], 5);
    let keys: Vec<&str> = published.body["type"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["headline", "price", "address", "cost", "sections"]);
    let draft = site.get(&format!("/types/{article}/draft")).await;
    expect(&draft, 404, "not_found");
    // The entry was not written again, and the old value has the new name.
    let path = format!("/entries/{first}/document?language=en");
    let read = site.get(&path).await.body;
    assert_eq!(
        (&read["number"], &read["type_version"]),
        (&json!(1), &json!(5))
    );
    assert_eq!(read["document"]["cost"], 3);
    assert!(read["document"].get("price").is_none());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_draft_takes_only_its_own_fields() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let quote = site.quote.clone();
    let other = site.type_of(&quote).await["fields"][0]["id"].clone();
    let draft = site.opened(&article).await;
    let with = |change: &dyn Fn(&mut Vec<Value>)| {
        let mut draft = draft.clone();
        change(draft["fields"].as_array_mut().unwrap());
        draft
    };
    let field =
        |id: &Value| json!({ "id": id, "key": "x", "name": "x", "shape": { "kind": "text" } });
    let nobody = json!(NOBODY);
    for (body, problem) in [
        (with(&|fields| fields.push(field(&other))), "unknown_field"),
        (with(&|fields| fields.push(field(&nobody))), "unknown_field"),
        (with(&|fields| fields.push(fields[0].clone())), "same_field"),
        (
            with(&|fields| {
                fields.pop();
            }),
            "missing_field",
        ),
    ] {
        let answer = site.save(&article, &body).await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"]["fields"], problem);
    }
    let many = with(&|fields| {
        fields.extend((0..57).map(
            |number| json!({ "key": format!("f{number}"), "name": "x", "shape": { "kind": "text" } }),
        ));
    });
    expect(&site.save(&article, &many).await, 409, "too_many");

    // A new field keeps the ID that it got, and one that goes before anybody had it is gone.
    let new = json!({ "key": "note", "name": "Note", "shape": { "kind": "text" } });
    let saved = site
        .save(&article, &with(&|fields| fields.push(new.clone())))
        .await
        .body;
    let mut draft = site.opened(&article).await;
    assert_eq!(draft["fields"], saved["fields"]);
    of(&mut draft, "note")["name"] = json!("Remark");
    let again = site.save(&article, &draft).await.body;
    assert_eq!(again["fields"][4]["id"], saved["fields"][4]["id"]);
    let mut draft = site.opened(&article).await;
    of(&mut draft, "note")["retired"] = json!(true);
    let again = site.save(&article, &draft).await.body;
    assert_eq!(again["fields"].as_array().unwrap().len(), 4);
    assert_eq!(again["changes"], json!([]));
    expect(&site.try_to_publish(&article).await, 409, "no_changes");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_draft_takes_no_inner_names() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let draft = site.opened(&article).await;
    for name in ["slot", "earlier", "position", "retired_at", "type_id"] {
        let mut wrong = draft.clone();
        wrong["fields"][0][name] = json!("price");
        let answer = site.save(&article, &wrong).await;
        assert_eq!(answer.status, 422, "{name} {answer:?}");
    }
    for name in ["version", "number", "changed_by", "values_changed_in"] {
        let mut wrong = draft.clone();
        wrong[name] = json!(9);
        let answer = site.save(&article, &wrong).await;
        assert_eq!(answer.status, 422, "{name} {answer:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn every_problem_of_a_draft_is_named_at_once() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["key"] = json!("Head Line");
    of(&mut draft, "price")["shape"] = json!({ "kind": "yes_no" });
    of(&mut draft, "sections")["name"] = json!("");
    let more = json!({ "key": "address", "name": "x", "shape": { "kind": "reference", "types": ["nothing"] } });
    draft["fields"].as_array_mut().unwrap().push(more);
    // Unfinished work can be saved.
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await;
    let mut found = problems(&review);
    found.sort();
    let wanted = [
        ("Head Line/key", "invalid_key"),
        ("address/key", "taken"),
        ("address/shape", "unknown_type"),
        ("price/shape", "other_kind"),
        ("sections/name", "required"),
    ];
    let wanted = wanted.map(|(path, problem)| (path.to_owned(), problem.to_owned()));
    assert_eq!(found, wanted);
    assert_eq!(review.body["effects"]["types"], json!([]));
    let body = json!({ "revision": 1, "seen": review.body["seen"] });
    let refused = site.post(&format!("/types/{article}/publish"), body).await;
    expect(&refused, 422, "invalid_content");
    assert_eq!(
        refused.body["error"]["problems"].as_array().unwrap().len(),
        5
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_type_of_another_project_is_not_found() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["name"] = json!("Title");
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let other = site.owner.project("Other").await;
    let other = format!("/projects/{other}");
    let mut stranger = site.test.member("stranger@example.com").await;
    let mut owner = site.owner.clone();
    for (method, path, body) in addresses(&article) {
        for (person, base) in [(&mut owner, &other), (&mut stranger, &site.base)] {
            let answer = ask(person, base, (method, path.clone(), body.clone())).await;
            assert_eq!(answer.status, 404, "{method} {base}{path} {answer:?}");
        }
    }
    for number in ["0", "9999", "x", "99999999999"] {
        let path = format!("/types/{article}/versions/{number}");
        assert_eq!(site.get(&path).await.status, 404, "{number}");
    }
    // Copying takes no type from elsewhere either.
    let body = json!({ "kind": "collection", "key": "copy", "name": "Copy", "copy_of": article });
    let answer = owner.post(&format!("{other}/types"), body).await;
    assert_eq!(answer.body["error"]["fields"]["copy_of"], "unknown");
    // Nothing was changed on the way.
    let of = site.type_of(&article).await;
    assert_eq!(
        (&of["version"], &of["archived_at"]),
        (&json!(4), &Value::Null)
    );
    assert_eq!(site.opened(&article).await["revision"], 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn publishing_a_type_needs_both_rights() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["name"] = json!("Title");
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let base = site.base.clone();
    for (rights, reads, drafts, publishes) in [
        (vec!["project.read"], false, false, false),
        (vec!["content.read"], true, false, false),
        (vec!["content.read", "types.publish"], true, false, false),
        (vec!["types.manage"], true, true, false),
    ] {
        let email = format!("{}@example.com", rights.join("-").replace('.', "-"));
        let mut person = site.person(&email, &rights).await;
        for (method, path, body) in addresses(&article) {
            let is_read = ["/uses", "/jobs"].iter().any(|end| path.ends_with(end));
            let may = if is_read || path.contains("/versions") {
                reads
            } else if path.ends_with("/publish") {
                publishes
            } else {
                drafts
            };
            // Whoever may do it would change the type for the next one, so only the refusals are asked here.
            if !may {
                let answer = ask(&mut person, &base, (method, path, body)).await;
                expect(&answer, 403, "permission_denied");
            }
        }
        // The older addresses publish at once, so they ask for both as well.
        let body = json!({ "key": "x", "name": "x", "shape": { "kind": "text" } });
        let answer = person
            .post(&format!("{base}/types/{article}/fields"), body)
            .await;
        expect(&answer, 403, "permission_denied");
    }
    let mut both = site
        .person("both@example.com", &["types.manage", "types.publish"])
        .await;
    let path = format!("{base}/types/{article}");
    let review = both.post(&format!("{path}/draft/check"), json!({})).await;
    let body = json!({ "revision": 1, "seen": review.body["seen"] });
    let answer = both.post(&format!("{path}/publish"), body).await;
    assert_eq!(answer.status, 200, "{answer:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_app_gets_no_more_than_its_maker() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let base = site.base.clone();
    let mut maker = site
        .person("maker@example.com", &["apps.manage", "types.manage"])
        .await;
    maker.add_phone().await;
    let app = |rights: &[&str]| json!({ "name": "Builder", "permissions": rights });
    let refused = maker
        .post(
            &format!("{base}/apps"),
            app(&["types.manage", "types.publish"]),
        )
        .await;
    expect(&refused, 409, "more_than_you");
    let made = maker
        .post(&format!("{base}/apps"), app(&["types.manage"]))
        .await;
    assert_eq!(made.status, 201, "{made:?}");
    let token = text(&made.body["token"]);
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["name"] = json!("Title");
    let path = format!("/types/{article}");
    let saved = site
        .program(&token, "PUT", &format!("{path}/draft"), draft)
        .await;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(saved.body["changed_by"], "Builder (app)");
    let review = site
        .program(&token, "POST", &format!("{path}/draft/check"), json!({}))
        .await;
    let body = json!({ "revision": 1, "seen": review.body["seen"] });
    let refused = site
        .program(&token, "POST", &format!("{path}/publish"), body.clone())
        .await;
    expect(&refused, 403, "permission_denied");

    let strong = site
        .post("/apps", app(&["types.manage", "types.publish"]))
        .await;
    let token = text(&strong.body["token"]);
    let published = site
        .program(&token, "POST", &format!("{path}/publish"), body)
        .await;
    assert_eq!(published.status, 200, "{published:?}");
    let versions = site.get(&format!("{path}/versions")).await.body;
    assert_eq!(versions["versions"][0]["published_by"], "Builder (app)");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_app_never_gets_a_private_value() {
    const SECRET: &str = "Costs us 4711";
    let mut site = Site::new().await;
    let (article, quote) = (site.article.clone(), site.quote.clone());
    for (of, key) in [(&article, "note"), (&quote, "source")] {
        let body = json!({ "key": key, "name": key, "shape": { "kind": "text" }, "settings": { "private": true } });
        let answer = site.post(&format!("/types/{of}/fields"), body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
    }
    let said = |words: &str| json!({ "_type": "quote", "_key": "a", "words": words });
    let mut with_source = said("Said");
    with_source["source"] = json!(SECRET);
    let entry = site
        .entry(json!({ "headline": "One", "address": "one", "note": SECRET, "sections": [with_source] }))
        .await;
    let app = json!({ "name": "Translator", "permissions": ["content.read", "content.update"] });
    let token = text(&site.post("/apps", app).await.body["token"]);
    let path = format!("/entries/{entry}/document");
    let query = format!("{path}?language=en");
    for query in [query.clone(), format!("{query}&number=1")] {
        let read = site.program(&token, "GET", &query, json!(null)).await;
        assert_eq!(read.status, 200, "{read:?}");
        assert_eq!(read.body["document"]["headline"], "One");
        assert_eq!(read.body["document"]["sections"], json!([said("Said")]));
        assert!(!read.text.contains(SECRET), "{read:?}");
    }
    // It saves what it read, and nothing of what it could not see is lost.
    let document = json!({ "headline": "Two", "address": "one", "sections": [said("Told")] });
    let body = json!({ "language": "en", "number": 1, "document": document });
    let saved = site.program(&token, "POST", &path, body).await;
    assert_eq!(saved.body["number"], 2, "{saved:?}");
    assert!(!saved.text.contains(SECRET), "{saved:?}");
    let seen = site.get(&query).await.body["document"].clone();
    assert_eq!(seen["headline"], "Two");
    assert_eq!(seen["note"], SECRET);
    assert_eq!(seen["sections"][0]["words"], "Told");
    assert_eq!(seen["sections"][0]["source"], SECRET);
    // What it sends for the field counts, also that it is empty.
    let document = json!({ "headline": "Two", "address": "one", "note": null });
    let body = json!({ "language": "en", "number": 2, "document": document });
    let saved = site.program(&token, "POST", &path, body).await;
    assert_eq!(saved.body["number"], 3, "{saved:?}");
    let seen = site.get(&query).await.body["document"].clone();
    assert_eq!(
        (&seen["note"], &seen["sections"]),
        (&Value::Null, &Value::Null)
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_forbidden_block_stops_publishing() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let shape = |blocks: Value| json!({ "kind": "rich_text", "form": "blocks", "blocks": blocks });
    site.field(&article, "body", shape(json!(["header", "quote"])), true)
        .await;
    let body = json!({ "blocks": [
        { "id": "a", "type": "paragraph", "data": { "text": [{ "text": "Hello" }] } },
        { "id": "b", "type": "header", "data": { "text": [{ "text": "Part" }], "level": 2 } },
    ] });
    let entry = site
        .entry(json!({ "headline": "One", "address": "one", "body": body }))
        .await;
    assert_eq!(site.publish(&entry, 1).await.status, 200);
    let mut draft = site.opened(&article).await;
    of(&mut draft, "body")["shape"]["blocks"] = json!(["quote"]);
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;
    assert_eq!(review["effects"]["types"][0]["fields"][0]["unfit"], 1);
    let misfit = &review["effects"]["misfits"][0];
    assert_eq!(misfit["path"], "body/b", "{review}");
    assert_eq!(misfit["entry"], entry.as_str());
    let published = site.try_to_publish(&article).await;
    assert_eq!(published.status, 200, "{published:?}");
    // Websites keep the text, and it cannot be published again before somebody changes it.
    let refused = site.publish(&entry, 1).await;
    expect(&refused, 422, "invalid_content");
    assert_eq!(refused.body["error"]["problems"][0]["path"], "body/b");
    let there = "select count(*) from published_documents where document::text like '%Part%'";
    assert_eq!(site.test.really(there).await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_component_shows_what_it_does_to_every_type() {
    let mut site = Site::new().await;
    let quote = site.quote.clone();
    let said = |words: &str| json!([{ "_type": "quote", "_key": "a", "words": words }]);
    site.entry(json!({ "headline": "One", "sections": said("Hello") }))
        .await;
    site.entry(json!({ "headline": "Two", "sections": said("") }))
        .await;
    site.entry(json!({ "headline": "Three" })).await;
    let page = site.add_type("single", "page").await;
    let shape = json!({ "kind": "component", "component": "quote" });
    site.field(&page, "top", shape, false).await;
    let body = json!({ "type": "page", "document": { "top": { "words": "Welcome" } } });
    assert_eq!(site.post("/entries", body).await.status, 201);

    let mut draft = site.opened(&quote).await;
    of(&mut draft, "words")["required"] = json!(true);
    of(&mut draft, "words")["shape"]["longest"] = json!(6);
    assert_eq!(site.save(&quote, &draft).await.status, 200);
    let review = site.check(&quote).await.body;
    let effects = review["effects"]["types"].as_array().unwrap();
    let short: Vec<Value> = effects
        .iter()
        .map(|of| {
            let field = &of["fields"][0];
            json!([
                of["key"],
                of["entries"],
                field["within"],
                field["holding"],
                field["filled"],
                field["unfit"],
                field["missing"]
            ])
        })
        .collect();
    assert_eq!(
        json!(short),
        json!([
            ["article", 3, "sections", 2, 1, 0, 1],
            ["page", 1, "top", 1, 1, 1, 0]
        ]),
        "{review}"
    );
    assert_eq!(review["effects"]["misfits"][0]["path"], "top/words");
    let uses = site.get(&format!("/types/{quote}/uses")).await.body;
    let fields: Vec<&str> = uses["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|of| of["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["sections", "top"]);

    // Websites on a server of their own prove no name. Only their keys show that they read.
    assert_eq!((&review["keys"], &uses["keys"]), (&json!(0), &json!(0)));
    let mut made = Vec::new();
    for environment in ["development", "development", "production"] {
        let body = json!({ "name": "Website", "kind": "secret", "environment": environment, "drafts": false, "lifetime": "180_days" });
        let key = site.post("/keys", body).await;
        assert_eq!(key.status, 201, "{key:?}");
        made.push(key.body["id"].as_str().unwrap().to_owned());
    }
    let revoked = site
        .post(&format!("/keys/{}/revoke", made[0]), json!({}))
        .await;
    assert!(revoked.status.is_success(), "{revoked:?}");
    assert_eq!(site.check(&quote).await.body["keys"], 1);
    let uses = site.get(&format!("/types/{quote}/uses")).await.body;
    assert_eq!(uses["keys"], 2);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_huge_draft_is_refused_early() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let mut draft = site.opened(&article).await;
    let helps = |draft: &mut Value, bytes: usize| {
        of(draft, "headline")["settings"] = json!({ "default": "a".repeat(bytes) });
    };
    // More than other requests may have.
    helps(&mut draft, 200 * 1024);
    let saved = site.save(&article, &draft).await;
    assert_eq!(saved.status, 200, "{}", saved.status);
    helps(&mut draft, 256 * 1024);
    expect(&site.save(&article, &draft).await, 413, "too_large");
    let path = format!("/types/{article}/draft/check");
    let long = json!({ "x": "a".repeat(70 * 1024) });
    let answer = site.post(&path, long).await;
    assert_ne!(answer.status, 500);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn checks_and_publishes_are_limited() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let path = format!("{}/types/{article}", site.base);
    for (method, path, body, limit) in [
        ("POST", format!("{path}/draft/check"), json!({}), 60),
        (
            "POST",
            format!("{path}/publish"),
            json!({ "revision": 1, "seen": "" }),
            60,
        ),
        (
            "PUT",
            format!("{path}/draft"),
            json!({ "revision": 9, "based_on": 4, "fields": [] }),
            60,
        ),
    ] {
        for _ in 0..limit {
            let answer = site.owner.write(method, &path, body.clone()).await;
            assert_ne!(answer.status, 429, "{path}");
        }
        let answer = site.owner.write(method, &path, body).await;
        expect(&answer, 429, "too_many");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn only_the_reviewed_draft_is_published() {
    let mut site = Site::new().await;
    let (article, quote) = (site.article.clone(), site.quote.clone());
    let path = format!("/types/{article}");
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["name"] = json!("Title");
    let publish =
        |review: &Value| json!({ "revision": review["revision"], "seen": review["seen"] });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;

    // Somebody saves the draft again.
    let mut later = site.opened(&article).await;
    of(&mut later, "price")["required"] = json!(true);
    assert_eq!(site.save(&article, &later).await.status, 200);
    let refused = site
        .post(&format!("{path}/publish"), publish(&review))
        .await;
    expect(&refused, 409, "changed_meanwhile");
    // The second of two people who opened the same draft keeps what they wrote.
    expect(&site.save(&article, &later).await, 409, "changed_meanwhile");

    // A component that it holds changes.
    let review = site.check(&article).await.body;
    site.field(&quote, "source", json!({ "kind": "text" }), false)
        .await;
    let refused = site
        .post(&format!("{path}/publish"), publish(&review))
        .await;
    expect(&refused, 409, "changed_meanwhile");
    let review = site.check(&article).await.body;
    let done = site
        .post(&format!("{path}/publish"), publish(&review))
        .await;
    assert_eq!(done.status, 200, "{done:?}");

    // Discarding asks for the revision as well.
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["help"] = json!("Short.");
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let gone = |revision: i32| format!("{path}/draft?revision={revision}");
    let refused = site.write("DELETE", &gone(2), json!({})).await;
    expect(&refused, 409, "changed_meanwhile");
    assert_eq!(site.write("DELETE", &gone(1), json!({})).await.status, 204);
    expect(
        &site.write("DELETE", &gone(1), json!({})).await,
        404,
        "not_found",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_builders_save_one_draft() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let path = format!("{}/types/{article}/draft", site.base);
    let draft = site.opened(&article).await;
    let saves = (0..4).map(|number| {
        let (mut person, path, mut draft) = (site.owner.clone(), path.clone(), draft.clone());
        of(&mut draft, "headline")["name"] = json!(format!("Title {number}"));
        tokio::spawn(async move { person.write("PUT", &path, draft).await })
    });
    let mut done = Vec::new();
    for save in saves.collect::<Vec<_>>() {
        done.push(save.await.unwrap().status.as_u16());
    }
    done.sort_unstable();
    assert_eq!(done, [200, 409, 409, 409]);
    assert_eq!(site.opened(&article).await["revision"], 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_save_and_a_publish_take_turns() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let entry = site.entry(json!({ "headline": "One", "price": 1 })).await;
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["key"] = json!("cost");
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;
    // Somebody is saving an entry, so the project is held for sharing.
    let mut saving = site.test.database.begin().await.unwrap();
    for sql in [
        "select set_config('rushwork.project', (select id::text from projects), true)",
        "select 1 from projects for share",
    ] {
        sqlx::query(sql).execute(&mut *saving).await.unwrap();
    }
    let mut owner = site.owner.clone();
    let path = format!("{}/types/{article}/publish", site.base);
    let body = json!({ "revision": 1, "seen": review["seen"] });
    let publish = tokio::spawn(async move { owner.post(&path, body).await });
    assert!(site.test.until_blocked().await);
    assert_eq!(site.type_of(&article).await["version"], 4);
    saving.commit().await.unwrap();
    assert_eq!(publish.await.unwrap().status, 200);

    // Whoever still has the old form is told, and a script that says no version is checked by the new one.
    let path = format!("/entries/{entry}/document");
    let save = |version: Value, key: &str| json!({ "language": "en", "number": 1, "type_version": version, "document": { key: 2 } });
    expect(
        &site.post(&path, save(json!(4), "price")).await,
        409,
        "type_changed",
    );
    expect(
        &site.post(&path, save(Value::Null, "price")).await,
        422,
        "invalid_content",
    );
    let body = json!({ "type": "article", "document": {}, "type_version": 4 });
    expect(&site.post("/entries", body).await, 409, "type_changed");
    assert_eq!(site.post(&path, save(json!(5), "cost")).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_changed_kind_ends_approvals() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let path = format!("/types/{article}");
    let body = json!({ "name": "Article", "needs_review": true });
    assert_eq!(site.write("PATCH", &path, body).await.status, 200);
    let mut reviewer = site
        .person("reviewer@example.com", &["content.read", "content.review"])
        .await;
    let entry = site
        .entry(json!({ "headline": "One", "address": "one", "price": 12 }))
        .await;
    let decision = format!("{}/entries/{entry}/review/decision", site.base);
    let approve = json!({ "language": "en", "number": 1, "decision": "approved" });
    assert_eq!(reviewer.post(&decision, approve.clone()).await.status, 200);
    // A new name for a field is no reason to look again.
    site.change(&article, |draft| {
        of(draft, "headline")["name"] = json!("Title");
    })
    .await;
    assert_eq!(site.publish(&entry, 1).await.status, 200);
    let quote = site.quote.clone();
    let summary = json!({ "from": "development", "entries": [entry], "types": [article, quote] });
    let environments = site.get("/environments").await.body;
    let environments = environments["environments"].as_array().unwrap();
    let production = environments
        .iter()
        .find(|environment| environment["kind"] == "production")
        .unwrap();
    let check = format!("/environments/{}/promotions/check", text(&production["id"]));
    let checked = site.post(&check, summary.clone()).await;
    assert_eq!(checked.body["problems"], json!([]), "{checked:?}");
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["shape"] = json!({ "kind": "decimal", "places": 2 });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;
    assert_eq!(review["effects"]["approvals"], 1, "{review}");
    assert_eq!(site.try_to_publish(&article).await.status, 200);
    site.release().await;
    let checked = site.post(&check, summary.clone()).await;
    assert_eq!(checked.body["problems"][0]["problem"], "review_needed");
    let read = site.get(&format!("/entries/{entry}")).await.body;
    assert_eq!(read["reviews"][0]["ended"], true, "{read}");
    assert_eq!(reviewer.post(&decision, approve).await.status, 200);
    let checked = site.post(&check, summary).await;
    assert_eq!(checked.body["problems"], json!([]), "{checked:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_broken_publish_changes_nothing() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["key"] = json!("cost");
    of(&mut draft, "headline")["settings"] = json!({ "private": true });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let before = site.type_of(&article).await;
    // Everything before the last step worked by then.
    let mut admin = site.test.admin().await;
    for sql in [
        "create function broken() returns trigger language plpgsql as $$ begin raise exception 'broken'; end $$",
        "create trigger broken before delete on type_drafts for each row execute function broken()",
    ] {
        sqlx::query(sql).execute(&mut admin).await.unwrap();
    }
    let answer = site.try_to_publish(&article).await;
    assert_eq!(answer.status, 500, "{answer:?}");
    assert_eq!(site.type_of(&article).await, before);
    let versions = "select count(*) from type_versions v join content_types t on t.id = v.type_id where t.key = 'article'";
    assert_eq!(site.test.really(versions).await, 4);
    let events = "select count(*) from audit_events where action = 'type.published'";
    assert_eq!(site.test.really(events).await, 0);
    sqlx::query("drop trigger broken on type_drafts")
        .execute(&mut admin)
        .await
        .unwrap();
    assert_eq!(site.try_to_publish(&article).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn publishing_a_type_is_recorded_without_values() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    site.change(&article, |draft| {
        of(draft, "headline")["settings"] = json!({ "default": "Marked-value" });
    })
    .await;
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["help"] = json!("Marked-help");
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let path = format!("/types/{article}");
    site.write("DELETE", &format!("{path}/draft?revision=1"), json!({}))
        .await;
    site.post(&format!("{path}/archive"), json!({})).await;
    site.post(&format!("{path}/reopen"), json!({})).await;
    let rows = site
        .test
        .as_owner("select action from audit_events where target_id = (select id from content_types where key = 'article') and action like 'type.%' order by at, id")
        .await;
    let actions: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
    let tail = &actions[actions.len() - 6..];
    assert_eq!(
        tail,
        [
            "type.draft_saved",
            "type.published",
            "type.draft_saved",
            "type.draft_discarded",
            "type.archived",
            "type.reopened"
        ]
    );
    let told = "select count(*) from audit_events e where to_jsonb(e)::text like '%Marked%'";
    assert_eq!(site.test.really(told).await, 0);
    // The version says who and what.
    let versions = site.get(&format!("{path}/versions")).await.body;
    let newest = &versions["versions"][0];
    assert_eq!(newest["published_by"], "Site Owner");
    assert_eq!(newest["changes"][0]["settings"], json!(["default"]));

    // A refusal is recorded as well.
    let mut reader = site.person("reader@example.com", &["content.read"]).await;
    let refused = reader
        .post(
            &format!("{}{path}/publish", site.base),
            json!({ "revision": 1, "seen": "" }),
        )
        .await;
    expect(&refused, 403, "permission_denied");
    let denied = "select count(*) from audit_events where action = 'access.denied'";
    assert_eq!(site.test.really(denied).await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_earlier_version_can_come_back() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let path = format!("/types/{article}");
    let entry = site.entry(json!({ "headline": "One", "price": 3 })).await;
    site.owner
        .clone()
        .release_types(&site.test, &site.base.clone(), "production")
        .await;
    site.change(&article, |draft| {
        of(draft, "price")["retired"] = json!(true);
        let fields = draft["fields"].as_array_mut().unwrap();
        fields.reverse();
        fields.push(json!({ "key": "note", "name": "Note", "shape": { "kind": "text" } }));
    })
    .await;
    // A new field with a name that an old version has too.
    site.change(&article, |draft| {
        of(draft, "headline")["key"] = json!("title");
        let fields = draft["fields"].as_array_mut().unwrap();
        fields.push(json!({ "key": "headline", "name": "Second", "shape": { "kind": "text" } }));
    })
    .await;
    let versions = site.get(&format!("{path}/versions")).await.body;
    let list = versions["versions"].as_array().unwrap();
    assert_eq!(list.len(), 6);
    assert_eq!(list[0]["used_in"], json!(["development"]));
    assert_eq!(list[2]["used_in"], json!(["production"]));
    assert_eq!(list[1]["moved"], true);
    assert_eq!(list[1]["fields"], 4);
    assert_eq!(list[5]["changes"], Value::Null);
    let older = site.get(&format!("{path}/versions?before=3")).await.body;
    assert_eq!(older["versions"].as_array().unwrap().len(), 2);
    let one = site.get(&format!("{path}/versions/4")).await.body;
    assert_eq!(one["fields"][0]["key"], "headline");
    assert!(!one.to_string().contains("slot"));

    let back = site
        .post(&format!("{path}/draft/from/4"), json!({ "revision": 0 }))
        .await;
    assert_eq!(back.status, 200, "{back:?}");
    let fields = back.body["fields"].as_array().unwrap();
    let short: Vec<Value> = fields
        .iter()
        .map(|field| json!([field["key"], field["retired"]]))
        .collect();
    assert_eq!(
        json!(short),
        json!([
            ["headline", false],
            ["address", false],
            ["price", false],
            ["sections", false],
            ["note", true],
            ["headline_2", true]
        ])
    );
    expect(
        &site
            .post(&format!("{path}/draft/from/4"), json!({ "revision": 0 }))
            .await,
        409,
        "changed_meanwhile",
    );
    let done = site.try_to_publish(&article).await;
    assert_eq!(done.body["number"], 7, "{done:?}");
    let read = site
        .get(&format!("/entries/{entry}/document?language=en"))
        .await;
    assert_eq!(
        read.body["document"],
        json!({ "headline": "One", "price": 3 })
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_field_that_becomes_private_leaves_the_copies() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let entry = site
        .entry(json!({ "headline": "One", "address": "one", "price": 4711 }))
        .await;
    assert_eq!(site.publish(&entry, 1).await.status, 200);
    let base = site.base.clone();
    let test = &site.test;
    site.owner.release_types(test, &base, "production").await;
    let body = json!({ "language": "en", "environment": "production", "number": 1 });
    let there = site.post(&format!("/entries/{entry}/publish"), body).await;
    assert_eq!(there.status, 200, "{there:?}");
    let copies = "select count(*) from published_documents where document::text like '%4711%'";
    assert_eq!(site.test.really(copies).await, 2);
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["settings"] = json!({ "private": true });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;
    assert_eq!(review["made_private"], json!(["price"]));
    assert_eq!(review["environments"][1]["environment"], "production");
    assert_eq!(site.try_to_publish(&article).await.status, 200);
    assert_eq!(site.test.really(copies).await, 1, "production keeps it");
    // The release moves the type alone, and the copy there loses the value all the same.
    let test = &site.test;
    site.owner.release_types(test, &base, "production").await;
    assert_eq!(site.test.really(copies).await, 0);
    let read = site
        .get(&format!("/entries/{entry}/document?language=en"))
        .await;
    assert_eq!(read.body["document"]["price"], 4711);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_archived_type_takes_nothing_new() {
    let mut site = Site::new().await;
    let (article, quote) = (site.article.clone(), site.quote.clone());
    let path = format!("/types/{article}");
    let entry = site
        .entry(json!({ "headline": "One", "address": "one" }))
        .await;
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["name"] = json!("Title");
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let done = site.post(&format!("{path}/archive"), json!({})).await;
    assert!(done.body["archived_at"].is_string(), "{done:?}");
    expect(&site.get(&format!("{path}/draft")).await, 404, "not_found");
    draft["revision"] = json!(0);
    let new = json!({ "type": "article", "document": {} });
    let field = json!({ "key": "x", "name": "x", "shape": { "kind": "text" } });
    let from = format!("{path}/draft/from/1");
    for answer in [
        site.save(&article, &draft).await,
        site.post(&from, json!({ "revision": 0 })).await,
        site.post("/entries", new.clone()).await,
        site.post(&format!("{path}/fields"), field).await,
        site.post(&format!("{path}/archive"), json!({})).await,
    ] {
        expect(&answer, 409, "type_archived");
    }
    // What is there can still be written and published.
    let save = json!({ "language": "en", "number": 1, "document": { "headline": "Two", "address": "two" } });
    let saved = site.post(&format!("/entries/{entry}/document"), save).await;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(site.publish(&entry, 2).await.status, 200);
    let open = site.post(&format!("{path}/reopen"), json!({})).await;
    assert_eq!(open.body["archived_at"], Value::Null);
    expect(
        &site.post(&format!("{path}/reopen"), json!({})).await,
        409,
        "not_archived",
    );
    assert_eq!(site.post("/entries", new).await.status, 201);
    let component = site
        .post(&format!("/types/{quote}/archive"), json!({}))
        .await;
    expect(&component, 409, "not_for_components");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_draft_has_a_schema_of_its_own() {
    let mut site = Site::new().await;
    let id = site.article.clone();
    let path = format!("/types/{id}/schema");
    let drafted = format!("{path}?draft=true");
    expect(&site.get(&drafted).await, 404, "not_found");
    let mut draft = site.opened(&id).await;
    of(&mut draft, "price")["key"] = json!("cost");
    of(&mut draft, "headline")["settings"] = json!({ "private": true });
    assert_eq!(site.save(&id, &draft).await.status, 200);

    let new = site.get(&drafted).await;
    assert_eq!(new.status, 200, "{new:?}");
    assert!(new.text.contains("\"cost\"") && !new.text.contains("\"headline\""));
    let old = site.get(&path).await;
    assert!(old.text.contains("\"price\"") && !old.text.contains("\"cost\""));
    let both = format!("{drafted}&environment=production");
    expect(&site.get(&both).await, 422, "invalid_fields");

    let mut reader = site.person("reader@example.com", &["content.read"]).await;
    let base = site.base.clone();
    assert_eq!(reader.get(&format!("{base}{path}")).await.status, 200);
    let refused = reader.get(&format!("{base}{drafted}")).await;
    expect(&refused, 403, "permission_denied");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_draft_closes_the_older_addresses() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let price = text(&site.type_of(&article).await["fields"][2]["id"]);
    let mut draft = site.opened(&article).await;
    of(&mut draft, "headline")["name"] = json!("Title");
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let shape = json!({ "kind": "number" });
    for (method, path, body) in [
        (
            "POST",
            format!("/types/{article}/fields"),
            json!({ "key": "x", "name": "x", "shape": shape }),
        ),
        (
            "POST",
            format!("/types/{article}/order"),
            json!({ "fields": [] }),
        ),
        (
            "PATCH",
            format!("/fields/{price}"),
            json!({ "name": "x", "shape": shape }),
        ),
        ("POST", format!("/fields/{price}/retire"), json!({})),
        ("POST", format!("/fields/{price}/restore"), json!({})),
    ] {
        let answer = site.write(method, &path, body).await;
        expect(&answer, 409, "draft_open");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_new_type_can_start_as_a_copy() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let body = json!({ "kind": "collection", "key": "news", "name": "News", "plural": "News items", "copy_of": article });
    let made = site.post("/types", body).await;
    assert_eq!(made.status, 201, "{made:?}");
    assert_eq!(made.body["plural"], "News items");
    let news = text(&made.body["id"]);
    let draft = site.opened(&news).await;
    let ids = |of: &Value| -> Vec<String> {
        let fields = of["fields"].as_array().unwrap().iter();
        fields.map(|field| text(&field["id"])).collect()
    };
    assert_eq!(draft["fields"].as_array().unwrap().len(), 4);
    let model = ids(&site.type_of(&article).await);
    assert!(ids(&draft).iter().all(|id| !model.contains(id)));
    let done = site.try_to_publish(&news).await;
    assert_eq!(done.body["number"], 1, "{done:?}");
    // Names are saved at once, and a missing one stays.
    let path = format!("/types/{news}");
    let named = site
        .write("PATCH", &path, json!({ "name": "Updates" }))
        .await;
    assert_eq!(named.body["plural"], "News items");
    let named = site
        .write("PATCH", &path, json!({ "name": "Updates", "plural": "" }))
        .await;
    assert_eq!(named.body["plural"], Value::Null);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn values_are_converted_when_a_kind_changes() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let fits = site
        .entry(json!({ "headline": "One", "address": "one", "price": 1250 }))
        .await;
    let long = site
        .entry(json!({ "headline": "Two", "address": "two", "price": 12.505 }))
        .await;
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["shape"] = json!({ "kind": "decimal", "places": 2 });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;
    assert_eq!(review["changes"][0]["changes"], json!(["kind_changed"]));
    let misfits = review["effects"]["misfits"].as_array().unwrap();
    assert_eq!(misfits.len(), 1, "{review}");
    assert_eq!(misfits[0]["entry"], long);
    assert_eq!(misfits[0]["problem"], "too_many_places");
    assert_eq!(misfits[0]["expected"], 2);
    let price = &review["effects"]["types"][0]["fields"][0];
    assert_eq!((&price["filled"], &price["unfit"]), (&json!(2), &json!(1)));
    let versions = "select count(*) from entry_versions";
    let before = site.test.really(versions).await;
    assert_eq!(site.try_to_publish(&article).await.status, 200);
    assert_eq!(
        site.test.really(versions).await,
        before,
        "no entry is rewritten"
    );

    let read = site.document(&fits).await;
    assert_eq!(read["document"]["price"], "1250.00");
    assert_eq!(read["kept"], json!([]));
    let read = site.document(&long).await;
    assert_eq!(read["document"].get("price"), None);
    assert_eq!(read["kept"][0]["path"], "price");
    assert_eq!(read["kept"][0]["value"], "12.505");
    // Saving something else does not lose what nobody could see.
    let mut document = read["document"].clone();
    document["headline"] = json!("Second");
    let saved = site.write_document(&long, 1, document).await;
    assert_eq!(saved.status, 200, "{saved:?}");
    assert_eq!(saved.body["kept"][0]["value"], "12.505");
    // One that is emptied stays empty, whatever kind the field gets later.
    let mut document = site.document(&fits).await["document"].clone();
    document.as_object_mut().unwrap().remove("price");
    assert_eq!(site.write_document(&fits, 1, document).await.status, 200);
    site.change(&article, |draft| {
        of(draft, "price")["shape"] = json!({ "kind": "number" });
    })
    .await;
    assert_eq!(site.document(&long).await["document"]["price"], 12.505);
    assert_eq!(site.document(&fits).await["document"].get("price"), None);

    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["shape"] = json!({ "kind": "date" });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let found = problems(&site.check(&article).await);
    assert_eq!(found, [("price/shape".to_owned(), "other_kind".to_owned())]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_check_opens_each_entry_once() {
    let mut site = Site::new().await;
    site.entry(json!({ "headline": "First", "address": "first", "price": 12 }))
        .await;
    let mut admin = site.test.admin().await;
    for sql in [
        "set session_replication_role = replica",
        "create temp table more as select n, gen_random_uuid() as id from generate_series(1, 2000) n",
        "insert into entries select r.* from entries e, more m, jsonb_populate_record(e, jsonb_build_object('id', m.id)) r",
        "insert into entry_languages select r.* from entry_languages l, more m, jsonb_populate_record(l, jsonb_build_object('entry_id', m.id, 'slug', null)) r",
        "insert into entry_versions select r.* from entry_versions v, more m, jsonb_populate_record(v, jsonb_build_object('entry_id', m.id)) r",
        "analyze",
    ] {
        sqlx::query(sql).execute(&mut admin).await.unwrap();
    }
    site.test.as_owner("select pg_stat_reset()").await;

    let article = site.article.clone();
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["shape"] = json!({ "kind": "decimal", "places": 2 });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;
    let effects = &review["effects"];
    assert_eq!(effects["types"][0]["entries"], 2001, "{effects}");
    assert_eq!(
        effects["types"][0]["fields"][0]["filled"], 2001,
        "{effects}"
    );
    assert_eq!(effects["more"], false, "{effects}");
    // A connection without work tells what it counted after 10 seconds.
    common::wait(11_000).await;
    let read = "select (seq_tup_read + coalesce(idx_tup_fetch, 0))::bigint from pg_stat_user_tables where relname = 'entry_versions'";
    let read = site.test.really(read).await;
    assert!((2001..5000).contains(&read), "{read} versions were opened");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_environment_with_the_earlier_kind_takes_only_earlier_values() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let entry = site
        .entry(json!({ "headline": "One", "address": "one", "price": 12 }))
        .await;
    site.release().await;
    site.change(&article, |draft| {
        of(draft, "price")["shape"] = json!({ "kind": "decimal", "places": 2 });
    })
    .await;
    // The price itself is the one from before, so production can take the new headline.
    let mut document = site.document(&entry).await["document"].clone();
    document["headline"] = json!("New");
    assert_eq!(
        site.write_document(&entry, 1, document.clone())
            .await
            .status,
        200
    );
    let there = site.publish_to("production", &entry, 2).await;
    assert_eq!(there.status, 200, "{there:?}");
    let copies = "select count(*) from published_documents where document ->> 'headline' = 'New' and document -> 'price' = '12'";
    assert_eq!(site.test.really(copies).await, 1);
    document["price"] = json!("12.50");
    assert_eq!(site.write_document(&entry, 2, document).await.status, 200);
    let refused = site.publish_to("production", &entry, 3).await;
    expect(&refused, 422, "invalid_content");
    let found = &refused.body["error"]["problems"];
    assert_eq!(found[0]["path"], "price", "{refused:?}");
    assert_eq!(found[0]["problem"], "not_released");
    assert_eq!(site.publish(&entry, 3).await.status, 200);
    site.release().await;
    let there = site.publish_to("production", &entry, 3).await;
    assert_eq!(there.status, 200, "{there:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_new_field_is_filled_in_the_background() {
    let mut site = Site::new().await;
    let mut entries = Vec::new();
    // More than one step reads.
    for number in 0..60 {
        let document = json!({ "headline": "One", "address": format!("entry-{number}") });
        entries.push(site.entry(document).await);
    }
    let gone = format!("/entries/{}", entries[7]);
    assert_eq!(site.write("DELETE", &gone, json!({})).await.status, 200);
    let job = site.add_filled("on_sale").await;
    assert_eq!(
        (&job["kind"], &job["state"]),
        (&json!("fill"), &json!("waiting"))
    );
    // Somebody was faster.
    let mut document = site.document(&entries[3]).await["document"].clone();
    document["on_sale"] = json!(true);
    assert_eq!(
        site.write_document(&entries[3], 1, document).await.status,
        200
    );
    site.test.send_mail().await;
    let job = site.job().await;
    assert_eq!(job["state"], "finished", "{job}");
    assert_eq!((&job["done"], &job["total"]), (&json!(58), &json!(58)));
    assert_eq!(
        site.document(&entries[3]).await["document"]["on_sale"],
        true
    );
    let filled = site.document(&entries[59]).await;
    assert_eq!(
        (&filled["document"]["on_sale"], &filled["number"]),
        (&json!(false), &json!(2))
    );
    let done = site.ask_job(&job, "stop").await;
    expect(&done, 409, "job_over");
    expect(&site.ask_job(&job, "retry").await, 409, "job_done");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn work_can_be_stopped_and_goes_on_later() {
    let mut site = Site::new().await;
    let entry = site
        .entry(json!({ "headline": "One", "address": "one" }))
        .await;
    let job = site.add_filled("on_sale").await;
    expect(&site.ask_job(&job, "retry").await, 409, "job_not_over");
    let stopped = site.ask_job(&job, "stop").await;
    assert_eq!(stopped.body["state"], "stopped", "{stopped:?}");
    assert!(stopped.body["stopped_by"].is_string());
    site.test.send_mail().await;
    assert_eq!(site.document(&entry).await["number"], 1);
    let again = site.ask_job(&job, "retry").await;
    assert_eq!(again.body["state"], "waiting", "{again:?}");
    site.test.send_mail().await;
    assert_eq!(site.document(&entry).await["document"]["on_sale"], false);
    // A step that runs a second time finds nothing to do.
    site.test
        .as_owner("update outbox_jobs set done_at = null, run_at = now() where kind = 'run_type_job' returning 1")
        .await;
    site.test.send_mail().await;
    assert_eq!(site.document(&entry).await["number"], 2);

    let other = site.add_filled("on_stock").await;
    assert_eq!(site.ask_job(&other, "stop").await.status, 200);
    let article = site.article.clone();
    site.change(&article, |draft| of(draft, "price")["name"] = json!("Cost"))
        .await;
    expect(&site.ask_job(&other, "retry").await, 409, "newer_version");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_job_stops_when_the_right_is_gone() {
    let mut site = Site::new().await;
    let entry = site
        .entry(json!({ "headline": "One", "address": "one" }))
        .await;
    let rights = ["content.read", "types.manage", "types.publish"];
    let mut person = site.person("builder@example.com", &rights).await;
    let job = site.add_filled("on_sale").await;
    assert_eq!(site.ask_job(&job, "stop").await.status, 200);
    let retry = format!(
        "{}/types/{}/jobs/{}/retry",
        site.base,
        site.article,
        text(&job["id"])
    );
    let retried = person.post(&retry, json!({})).await;
    assert_eq!(retried.status, 200, "{retried:?}");
    site.test
        .as_owner("delete from role_permissions where permission = 'types.publish' returning 1")
        .await;
    site.test.send_mail().await;
    let job = site.job().await;
    assert_eq!(job["state"], "stopped", "{job}");
    assert_eq!(job["problem"], "permission_denied");
    assert_eq!(site.document(&entry).await["number"], 1);
    expect(
        &person.post(&retry, json!({})).await,
        403,
        "permission_denied",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn starting_work_is_limited() {
    let mut site = Site::new().await;
    let job = site.add_filled("on_sale").await;
    for _ in 0..9 {
        site.ask_job(&job, "retry").await;
    }
    expect(&site.ask_job(&job, "retry").await, 429, "too_many");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn only_fields_with_a_start_value_are_filled() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["name"] = json!("Cost");
    let price = of(&mut draft, "price")["id"].clone();
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let review = site.check(&article).await.body;
    for field in [price, json!(NOBODY)] {
        let body =
            json!({ "revision": review["revision"], "seen": review["seen"], "fill": [field] });
        let answer = site.post(&format!("/types/{article}/publish"), body).await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"]["fill"], "no_start_value");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_private_value_inside_a_component_leaves_the_copies_too() {
    let mut site = Site::new().await;
    let part = json!([{ "_type": "quote", "_key": "a", "words": "Secret words" }]);
    let entry = site
        .entry(json!({ "headline": "One", "address": "one", "sections": part }))
        .await;
    assert_eq!(site.publish(&entry, 1).await.status, 200);
    site.release().await;
    assert_eq!(site.publish_to("production", &entry, 1).await.status, 200);
    let copies =
        "select count(*) from published_documents where document::text like '%Secret words%'";
    assert_eq!(site.test.really(copies).await, 2);
    let quote = site.quote.clone();
    let answer = site
        .change(&quote, |draft| {
            of(draft, "words")["settings"] = json!({ "private": true });
        })
        .await;
    let job = &answer["jobs"][0];
    assert_eq!(
        (&job["kind"], &job["environment"]),
        (&json!("clean"), &json!("development"))
    );
    let stop = format!("/types/{quote}/jobs/{}/stop", text(&job["id"]));
    expect(&site.post(&stop, json!({})).await, 409, "job_must_finish");
    site.test.send_mail().await;
    assert_eq!(
        site.test.really(copies).await,
        1,
        "production keeps it until the release"
    );
    site.release().await;
    site.test.send_mail().await;
    assert_eq!(site.test.really(copies).await, 0);
    let read = site.document(&entry).await;
    assert_eq!(read["document"]["sections"][0]["words"], "Secret words");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_reference_can_be_chosen_only_once() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    let shape = |once: bool| json!({ "kind": "reference", "types": ["article"], "many": true, "once": once });
    site.field(&article, "related", shape(true), false).await;
    let target = site
        .entry(json!({ "headline": "Target", "address": "target" }))
        .await;
    let first = json!({ "headline": "One", "address": "one", "related": [target] });
    let first = site.entry(first).await;
    let second = json!({ "headline": "Two", "address": "two", "related": [target] });
    let body = json!({ "type": "article", "document": second });
    let refused = site.post("/entries", body.clone()).await;
    expect(&refused, 422, "invalid_content");
    let found = &refused.body["error"]["problems"][0];
    assert_eq!(found["problem"], "chosen_already", "{refused:?}");
    assert!(text(&found["path"]).starts_with("related"));
    // The one that has it can be saved again.
    let mut document = site.document(&first).await["document"].clone();
    document["headline"] = json!("First");
    assert_eq!(site.write_document(&first, 1, document).await.status, 200);

    site.change(&article, |draft| {
        of(draft, "related")["shape"] = shape(false)
    })
    .await;
    assert_eq!(site.post("/entries", body).await.status, 201);
    let mut draft = site.opened(&article).await;
    of(&mut draft, "related")["shape"] = shape(true);
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let found = problems(&site.check(&article).await);
    assert_eq!(
        found,
        [("related/shape".to_owned(), "chosen_twice".to_owned())]
    );
}

impl Site {
    /// Turns settings on for a field, and lets the worker finish what that needs.
    async fn set(&mut self, key: &str, settings: Value) -> Value {
        let article = self.article.clone();
        let answer = self
            .change(&article, |draft| of(draft, key)["settings"] = settings)
            .await;
        self.test.send_mail().await;
        answer
    }

    /// Articles with a number that no two may share.
    async fn with_numbers() -> Self {
        let mut site = Self::new().await;
        let article = site.article.clone();
        site.field(&article, "number", json!({ "kind": "text" }), false)
            .await;
        site.set("number", json!({ "unique": true })).await;
        let job = site.job().await;
        assert_eq!(
            (&job["kind"], &job["state"], &job["environment"]),
            (&json!("unique"), &json!("finished"), &json!("development"))
        );
        site
    }

    async fn try_entry(&mut self, address: &str, number: &str) -> Answer {
        let document = json!({ "headline": address, "address": address, "number": number });
        let body = json!({ "type": "article", "document": document });
        self.post("/entries", body).await
    }

    async fn numbered(&mut self, address: &str, number: &str) -> String {
        let answer = self.try_entry(address, number).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        text(&answer.body["id"])
    }

    async fn renumber(&mut self, entry: &str, version: i32, number: &str) -> Answer {
        let mut document = self.document(entry).await["document"].clone();
        document["number"] = json!(number);
        self.write_document(entry, version, document).await
    }
}

fn refused(answer: &Answer, path: &str, problem: &str) {
    expect(answer, 422, "invalid_content");
    let expected = json!([{ "path": path, "problem": problem }]);
    assert_eq!(answer.body["error"]["problems"], expected, "{answer:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn taken_names_no_other_entry() {
    let mut site = Site::with_numbers().await;
    let first = site.numbered("one", "AB-1").await;
    // Only the field is named, and that is all of the problem.
    let answer = site.try_entry("two", "AB-1").await;
    refused(&answer, "number", "taken");
    assert!(!answer.text.contains(&first));
    let count = "select count(*) from entries";
    assert_eq!(site.test.really(count).await, 1, "nothing was saved");
    // It is exact.
    let second = site.numbered("two", "ab-1").await;
    // Its own value takes nothing away.
    assert_eq!(site.renumber(&first, 1, "AB-1").await.status, 200);
    refused(&site.renumber(&second, 1, "AB-1").await, "number", "taken");
    // A text that is longer than the part in the index still counts to its last letter.
    let long = "x".repeat(400);
    site.numbered("three", &format!("{long}a")).await;
    site.numbered("four", &format!("{long}b")).await;
    refused(
        &site.try_entry("five", &format!("{long}b")).await,
        "number",
        "taken",
    );
    // Nothing is not a value.
    for address in ["six", "seven"] {
        site.entry(json!({ "headline": address, "address": address }))
            .await;
    }

    // Who deletes an entry gives the value away, and does not get it back.
    let gone = format!("/entries/{first}");
    assert_eq!(site.write("DELETE", &gone, json!({})).await.status, 200);
    assert_eq!(site.renumber(&second, 1, "AB-1").await.status, 200);
    let restored = site.post(&format!("{gone}/restore"), json!({})).await;
    assert_eq!(restored.status, 200, "{restored:?}");
    let version = site.document(&first).await["number"].as_i64().unwrap();
    let version = i32::try_from(version).unwrap();
    let kept = json!({ "headline": "First", "address": "one", "number": "AB-1" });
    refused(
        &site.write_document(&first, version, kept).await,
        "number",
        "taken",
    );
    assert_eq!(site.renumber(&first, version, "AB-2").await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_saves_cannot_take_one_value() {
    let mut site = Site::with_numbers().await;
    let mut entries = Vec::new();
    for number in 0..6 {
        let value = format!("own-{number}");
        entries.push(site.numbered(&value, &value).await);
    }
    let saves = entries.iter().map(|entry| {
        let (mut owner, base) = (site.owner.clone(), site.base.clone());
        let entry = entry.clone();
        tokio::spawn(async move {
            let path = format!("{base}/entries/{entry}/document");
            let document = json!({ "headline": "Same", "address": entry, "number": "same" });
            let body = json!({ "language": "en", "number": 1, "document": document });
            owner.post(&path, body).await
        })
    });
    let saves: Vec<_> = saves.collect();
    let mut taken = 0;
    for save in saves {
        let answer = save.await.unwrap();
        if answer.status == 200 {
            taken += 1;
        } else {
            refused(&answer, "number", "taken");
        }
    }
    assert_eq!(taken, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn equal_values_are_shown_before_a_rule_starts() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    site.field(&article, "number", json!({ "kind": "text" }), false)
        .await;
    let lamp = site.numbered("table-lamp", "7").await;
    let other = site.numbered("floor-lamp", "7").await;
    site.numbered("desk-lamp", "8").await;
    let published = site
        .change(&article, |draft| {
            of(draft, "number")["settings"] = json!({ "unique": true });
        })
        .await;
    assert_eq!(published["jobs"][0]["kind"], "unique", "{published}");
    // Nobody is refused before the rule is on.
    let third = site.numbered("ceiling-lamp", "8").await;
    site.test.send_mail().await;
    let job = site.job().await;
    assert_eq!(
        (&job["state"], &job["problem"]),
        (&json!("failed"), &json!("same_values")),
        "{job}"
    );
    let named = job["entries"].as_array().unwrap();
    assert_eq!(named.len(), 4, "{job}");
    let titles: Vec<_> = named.iter().map(|entry| text(&entry["title"])).collect();
    assert!(titles.contains(&"table-lamp".to_owned()), "{titles:?}");
    site.numbered("wall-lamp", "8").await;

    // Who may not read content learns that there are some, and not which.
    let mut builder = site.person("builder@example.com", &["types.manage"]).await;
    let jobs = builder
        .get(&format!("{}/types/{article}/jobs", site.base))
        .await;
    assert_eq!(jobs.body["jobs"][0]["state"], "failed", "{jobs:?}");
    assert_eq!(jobs.body["jobs"][0]["entries"], json!([]));
    assert!(!jobs.text.contains("lamp"), "{jobs:?}");

    let wall = "select count(*) from entry_values where taken";
    assert_eq!(site.test.really(wall).await, 0);
    assert_eq!(site.renumber(&other, 1, "9").await.status, 200);
    assert_eq!(site.renumber(&third, 1, "10").await.status, 200);
    // One pair is left.
    assert_eq!(site.ask_job(&job, "retry").await.status, 200);
    site.test.send_mail().await;
    let job = site.job().await;
    assert_eq!(job["entries"].as_array().unwrap().len(), 2, "{job}");
    let last = text(&job["entries"][0]["id"]);
    assert_eq!(site.renumber(&last, 1, "11").await.status, 200);
    assert_eq!(site.ask_job(&job, "retry").await.status, 200);
    site.test.send_mail().await;
    let job = site.job().await;
    assert_eq!(
        (&job["state"], &job["entries"]),
        (&json!("finished"), &json!([])),
        "{job}"
    );
    refused(&site.renumber(&lamp, 1, "9").await, "number", "taken");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_rule_can_be_turned_off_and_follows_the_field() {
    let mut site = Site::with_numbers().await;
    let first = site.numbered("one", "5").await;
    let article = site.article.clone();
    // A new name needs no work, and the rule stays.
    let renamed = site
        .change(&article, |draft| of(draft, "number")["key"] = json!("code"))
        .await;
    assert_eq!(renamed["jobs"], json!([]), "{renamed}");
    let same = |address: &str| json!({ "type": "article", "document": { "headline": address, "address": address, "code": "5" } });
    refused(&site.post("/entries", same("two")).await, "code", "taken");
    // "05" and "5" are two texts and one number, which nobody knew before.
    let body = json!({ "type": "article", "document": { "headline": "Two", "address": "two", "code": "05" } });
    assert_eq!(site.post("/entries", body).await.status, 201);
    let changed = site
        .change(&article, |draft| {
            of(draft, "code")["shape"] = json!({ "kind": "number" });
        })
        .await;
    assert_eq!(changed["jobs"][0]["kind"], "unique", "{changed}");
    site.test.send_mail().await;
    let job = site.job().await;
    assert_eq!(job["problem"], "same_values", "{job}");

    let off = site.set("code", json!({})).await;
    assert_eq!(off["jobs"], json!([]), "{off}");
    assert_eq!(
        site.test.really("select count(*) from entry_values").await,
        0
    );
    assert_eq!(
        site.test.really("select count(*) from field_indexes").await,
        0
    );
    let five = json!({ "type": "article", "document": { "headline": "3", "address": "three", "code": 5 } });
    assert_eq!(site.post("/entries", five).await.status, 201);
    assert_eq!(site.document(&first).await["document"]["code"], 5);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_email_is_the_same_in_any_case_and_a_language_is_alone() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    site.field(&article, "contact", json!({ "kind": "email" }), false)
        .await;
    site.field(&article, "code", json!({ "kind": "text" }), true)
        .await;
    site.change(&article, |draft| {
        for key in ["contact", "code"] {
            of(draft, key)["settings"] = json!({ "unique": true });
        }
    })
    .await;
    site.test.send_mail().await;
    let first = site
        .entry(json!({ "headline": "One", "address": "one", "contact": "Shop@Example.com", "code": "a" }))
        .await;
    let body = json!({ "type": "article", "document": { "headline": "Two", "address": "two", "contact": "shop@example.com", "code": "b" } });
    refused(&site.post("/entries", body).await, "contact", "taken");
    assert_eq!(
        site.post("/languages", json!({ "code": "de" }))
            .await
            .status,
        201
    );
    // "a" is taken in English and free in German.
    let second = site
        .entry(json!({ "headline": "Two", "address": "two", "code": "b" }))
        .await;
    let german = |code: &str| json!({ "language": "de", "number": 0, "document": { "headline": "Zwei", "address": "zwei", "code": code } });
    let path = format!("/entries/{second}/document");
    assert_eq!(site.post(&path, german("a")).await.status, 200);
    let mut other = german("a");
    other["document"]["address"] = json!("eins");
    let path = format!("/entries/{first}/document");
    refused(&site.post(&path, other).await, "code", "taken");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_value_is_free_on_a_website_before_somebody_else_publishes_it() {
    let mut site = Site::with_numbers().await;
    let first = site.numbered("one", "A").await;
    let second = site.numbered("two", "B").await;
    site.release().await;
    site.test.send_mail().await;
    for environment in ["development", "production"] {
        for entry in [&first, &second] {
            let answer = site.publish_to(environment, entry, 1).await;
            assert_eq!(answer.status, 200, "{answer:?}");
        }
    }
    // The drafts swap in three steps, and the copies are still as they were.
    assert_eq!(site.renumber(&first, 1, "C").await.status, 200);
    assert_eq!(site.renumber(&second, 1, "A").await.status, 200);
    assert_eq!(site.renumber(&first, 2, "B").await.status, 200);
    let early = site.publish(&second, 2).await;
    refused(&early, "number", "taken_live");
    assert!(!early.text.contains(&first), "{early:?}");
    let copies = "select count(*) from published_values where taken";
    assert_eq!(site.test.really(copies).await, 4);

    // One after the other works in development. A release moves both at the same moment.
    assert_eq!(
        site.post(
            &format!("/entries/{first}/unpublish"),
            json!({ "environment": "development", "language": "en" })
        )
        .await
        .status,
        200
    );
    assert_eq!(site.publish(&second, 2).await.status, 200);
    assert_eq!(site.publish(&first, 3).await.status, 200);
    let (base, mut owner) = (site.base.clone(), site.owner.clone());
    let to = owner.environment(&base, "production").await;
    let path = format!("{base}/environments/{to}/promotions");
    let alone = json!({ "from": "development", "entries": [second] });
    let summary = owner.post(&format!("{path}/check"), alone).await;
    let found = &summary.body["problems"][0];
    assert_eq!(
        (&found["problem"], &found["path"]),
        (&json!("taken_live"), &json!("number")),
        "{summary:?}"
    );
    let mut both = json!({ "from": "development", "entries": [first, second] });
    let summary = owner.post(&format!("{path}/check"), both.clone()).await;
    assert_eq!(summary.body["problems"], json!([]), "{summary:?}");
    both["id"] = json!(uuid::Uuid::now_v7());
    both["seen"] = summary.body["seen"].clone();
    let started = owner.post(&path, both).await;
    assert_eq!(started.status, 202, "{started:?}");
    site.test.send_mail().await;
    let release = format!("/releases/{}", text(&started.body["id"]));
    assert_eq!(site.get(&release).await.body["state"], "finished");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn preparing_stops_with_the_right_and_with_a_newer_version() {
    let mut site = Site::new().await;
    let article = site.article.clone();
    site.field(&article, "number", json!({ "kind": "text" }), false)
        .await;
    for number in 0..3 {
        site.numbered(&format!("entry-{number}"), "same").await;
    }
    let published = site
        .change(&article, |draft| {
            of(draft, "number")["settings"] = json!({ "filter": true });
        })
        .await;
    let job = published["jobs"][0].clone();
    assert_eq!(job["kind"], "filter");
    assert_eq!(site.ask_job(&job, "stop").await.status, 200);
    let rights = ["types.manage", "types.publish"];
    let mut person = site.person("builder@example.com", &rights).await;
    let retry = format!(
        "{}/types/{article}/jobs/{}/retry",
        site.base,
        text(&job["id"])
    );
    assert_eq!(person.post(&retry, json!({})).await.status, 200);
    site.test
        .as_owner("delete from role_permissions where permission = 'types.publish' returning 1")
        .await;
    site.test.send_mail().await;
    let stopped = site.job().await;
    assert_eq!(
        (&stopped["state"], &stopped["problem"]),
        (&json!("stopped"), &json!("permission_denied")),
        "{stopped}"
    );
    let ready = "select count(*) from field_indexes where state = 'ready'";
    assert_eq!(site.test.really(ready).await, 0);

    // The next version starts it again, and the older work has nothing left to do.
    site.change(&article, |draft| of(draft, "price")["name"] = json!("Cost"))
        .await;
    expect(&site.ask_job(&job, "retry").await, 409, "newer_version");
    site.test.send_mail().await;
    let done = site.job().await;
    assert_eq!(
        (&done["state"], &done["done"], &done["total"]),
        (&json!("finished"), &json!(3), &json!(3)),
        "{done}"
    );
    assert_eq!(site.test.really(ready).await, 1);
    let rows = "select count(*) from entry_values";
    assert_eq!(site.test.really(rows).await, 3);
    // A step that runs a second time changes nothing.
    site.test
        .as_owner("update type_jobs set state = 'waiting', ended_at = null, after_entry = null where kind = 'filter' and state = 'finished' returning 1")
        .await;
    site.test
        .as_owner("update outbox_jobs set done_at = null, run_at = now() where kind = 'run_type_job' returning 1")
        .await;
    site.test.send_mail().await;
    assert_eq!(site.test.really(rows).await, 3);
    assert_eq!(site.test.really(ready).await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn rules_that_make_no_sense_are_refused() {
    let mut site = Site::new().await;
    let (article, quote) = (site.article.clone(), site.quote.clone());
    let mut draft = site.opened(&article).await;
    of(&mut draft, "price")["settings"] = json!({ "private": true, "filter": true });
    of(&mut draft, "headline")["settings"] = json!({ "unique": true, "default": "Hello" });
    of(&mut draft, "sections")["settings"] = json!({ "filter": true });
    of(&mut draft, "address")["settings"] = json!({ "unique": true });
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let mut found = problems(&site.check(&article).await);
    found.sort();
    let expected = [
        ("address/unique", "not_possible"),
        ("headline/unique", "has_default"),
        ("price/filter", "private"),
        ("sections/filter", "not_possible"),
    ];
    let expected = expected.map(|(place, problem)| (place.to_owned(), problem.to_owned()));
    assert_eq!(found, expected);

    let mut draft = site.opened(&quote).await;
    of(&mut draft, "words")["settings"] = json!({ "filter": true, "unique": true });
    assert_eq!(site.save(&quote, &draft).await.status, 200);
    let found = problems(&site.check(&quote).await);
    let expected = ["words/filter", "words/unique"]
        .map(|place| (place.to_owned(), "not_in_components".to_owned()));
    assert_eq!(found, expected);

    let revision = site.opened(&article).await["revision"].clone();
    let discard = format!("/types/{article}/draft?revision={revision}");
    assert_eq!(site.write("DELETE", &discard, json!({})).await.status, 204);
    let mut draft = site.opened(&article).await;
    let more = (0..16).map(|number| {
        let key = format!("field_{number}");
        json!({ "key": key, "name": key, "shape": { "kind": "text" }, "settings": { "filter": true } })
    });
    draft["fields"].as_array_mut().unwrap().extend(more);
    assert_eq!(site.save(&article, &draft).await.status, 200);
    let found = problems(&site.check(&article).await);
    assert_eq!(
        found,
        [("field_15/filter".to_owned(), "too_many_filters".to_owned())]
    );
}
