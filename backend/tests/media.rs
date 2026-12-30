//! Uploads, the check of each file, and what may be deleted.
//! Run with: cargo test --test media -- --ignored

mod common;

use std::io::Cursor;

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
    shelf: Shelf,
}

fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

fn photo(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(width, height, image::Rgb([200, 90, 10]))
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    bytes.into_inner()
}

impl Site {
    async fn new() -> Self {
        let (shelf, url) = Shelf::start().await;
        let test = Test::with(&[
            ("STORAGE_URL", &url),
            ("STORAGE_KEY_ID", "marked-id"),
            ("STORAGE_SECRET_KEY", "marked-storage-secret"),
            ("MEDIA_URL", "https://media.example.com/files"),
            ("MEDIA_MAX_MB", "1"),
        ])
        .await;
        let mut owner = test.set_up().await;
        owner.add_phone().await;
        test.send_mail().await;
        let project = owner.project("Example site").await;
        Self {
            test,
            owner,
            base: format!("/projects/{project}"),
            shelf,
        }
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

    /// Returns the ID and the place in the storage. The browser would send the file to the address.
    async fn start(&mut self, name: &str, bytes: usize) -> (String, String) {
        let body = json!({ "name": name, "bytes": bytes });
        let answer = self.post("/media", body).await;
        assert_eq!(answer.status, 201, "{answer:?}");
        let url = url::Url::parse(answer.body["url"].as_str().unwrap()).unwrap();
        let query = url.query().unwrap();
        assert!(query.contains("X-Amz-SignedHeaders=content-length%3Bhost"));
        assert!(query.contains("X-Amz-Expires=900"));
        let id = answer.body["id"].as_str().unwrap().to_owned();
        (id, url.path().to_owned())
    }

    async fn upload(&mut self, name: &str, bytes: &[u8]) -> Value {
        let (id, place) = self.start(name, bytes.len()).await;
        self.shelf.put(&place, bytes);
        self.check(&id).await
    }

    async fn check(&mut self, id: &str) -> Value {
        let answer = self.post(&format!("/media/{id}/uploaded"), json!({})).await;
        assert_eq!(answer.body["state"], "checking", "{answer:?}");
        assert!(answer.body["url"].is_null());
        self.test.send_mail().await;
        self.get(&format!("/media/{id}")).await.body
    }

    /// What a website gets at `/delivery/v1/site`.
    async fn site_of(&mut self, key: &str, tag: &str) -> Answer {
        let request = Request::get("/delivery/v1/site")
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {key}"))
            .header(header::IF_NONE_MATCH, tag);
        self.owner.send(request.body(Body::empty()).unwrap()).await
    }

    async fn names(&mut self, query: &str) -> Vec<String> {
        let answer = self.get(&format!("/media?{query}")).await;
        let media = answer.body["media"].as_array().unwrap();
        let name = |file: &Value| file["name"].as_str().unwrap().to_owned();
        media.iter().map(name).collect()
    }
}

/// `https://media.example.com/files/...` is what the storage has in the public bucket.
fn stored(url: &Value) -> String {
    let path = url.as_str().unwrap();
    path.replace("https://media.example.com/files/", "/rushwork-media/")
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_picture_is_written_again_before_anyone_sees_it() {
    let mut site = Site::new().await;
    let mut bytes = photo(900, 600);
    bytes.extend_from_slice(b"<script>alert(1)</script>");
    let file = site.upload("Hafen Größe <1>.jpg", &bytes).await;
    assert_eq!(file["state"], "ready", "{file}");
    assert_eq!(
        (&file["width"], &file["height"]),
        (&json!(900), &json!(600))
    );
    assert_eq!(file["kind"], "image");
    let url = file["url"].as_str().unwrap();
    assert!(url.ends_with("/hafen-gro-e-1.jpg"), "{url}");
    let sizes = file["sizes"].as_array().unwrap();
    let widths: Vec<_> = sizes.iter().map(|size| size["width"].clone()).collect();
    assert_eq!(widths, [json!(320), json!(640)]);

    for url in sizes.iter().map(|size| &size["url"]).chain([&file["url"]]) {
        let (bytes, headers) = site.shelf.get(&stored(url)).unwrap();
        assert!(bytes.starts_with(b"\xFF\xD8\xFF"));
        assert!(!bytes.windows(7).any(|part| part == b"<script"));
        assert_eq!(headers["content-type"], "image/jpeg");
        assert_eq!(
            headers["cache-control"],
            "public, max-age=31536000, immutable"
        );
    }
    let stored = site
        .test
        .count("select count(*) from audit_events where action = 'media.uploaded'");
    assert_eq!(stored.await, 1);
    assert_eq!(site.names("").await, ["Hafen Größe <1>.jpg"]);
    assert_eq!(site.names("q=HAFEN&kinds=image,video").await.len(), 1);
    assert!(site.names("kinds=file").await.is_empty());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn what_a_file_is_comes_from_its_bytes() {
    let mut site = Site::new().await;
    for (name, bytes, problem) in [
        (
            "photo.jpg",
            &b"<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>"[..],
            "unknown_kind",
        ),
        (
            "photo.png",
            b"<!DOCTYPE html><script>alert(1)</script>",
            "unknown_kind",
        ),
        ("setup.pdf", b"MZ\x90\x00\x03", "unknown_kind"),
        (
            "photo.jpg",
            b"\xFF\xD8\xFF\xE0 and nothing more",
            "broken_picture",
        ),
    ] {
        let file = site.upload(name, bytes).await;
        assert_eq!(
            (&file["state"], &file["problem"]),
            (&json!("refused"), &json!(problem))
        );
        assert!(file["url"].is_null());
    }
    assert!(site.shelf.paths("rushwork-media").is_empty());
    assert!(
        site.names("").await.is_empty(),
        "refused files are not in the list"
    );

    let file = site.upload("Prices.exe", b"%PDF-1.7 and so on").await;
    assert_eq!(
        (&file["kind"], &file["content_type"]),
        (&json!("file"), &json!("application/pdf"))
    );
    let (_, headers) = site.shelf.get(&stored(&file["url"])).unwrap();
    assert_eq!(headers["content-disposition"], "attachment");
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(headers["x-amz-metadata-directive"], "REPLACE");
    let film = site
        .upload("Film.mp4", b"\0\0\0\x20ftypisom and so on")
        .await;
    let (_, headers) = site.shelf.get(&stored(&film["url"])).unwrap();
    assert_eq!(headers["content-disposition"], "inline");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn only_the_announced_size_counts() {
    let mut site = Site::new().await;
    for (body, field, problem) in [
        (json!({ "name": "a.jpg", "bytes": 0 }), "bytes", "required"),
        (
            json!({ "name": "a.jpg", "bytes": 1024 * 1024 + 1 }),
            "bytes",
            "too_big",
        ),
        (json!({ "name": " ", "bytes": 5 }), "name", "required"),
        (
            json!({ "name": "a\u{202e}gpj.exe", "bytes": 5 }),
            "name",
            "invalid_name",
        ),
    ] {
        let answer = site.post("/media", body).await;
        expect(&answer, 422, "invalid_fields");
        assert_eq!(answer.body["error"]["fields"][field], problem, "{answer:?}");
    }
    let (id, _) = site.start("never-sent.jpg", 100).await;
    assert_eq!(site.check(&id).await["problem"], "incomplete");
    let (id, place) = site.start("other.pdf", 100).await;
    site.shelf.put(&place, b"%PDF-1.7 shorter");
    assert_eq!(site.check(&id).await["problem"], "incomplete");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_file_in_use_stays() {
    let mut site = Site::new().await;
    let picture = site.upload("a.jpg", &photo(20, 20)).await;
    let paper = site.upload("b.pdf", b"%PDF-1.7 b").await;
    let answer = site
        .post(
            "/types",
            json!({ "kind": "collection", "key": "article", "name": "Article" }),
        )
        .await;
    let path = format!("/types/{}/fields", answer.body["id"].as_str().unwrap());
    let nothing =
        json!({ "key": "none", "name": "None", "shape": { "kind": "media", "kinds": [] } });
    let answer = site.post(&path, nothing).await;
    assert_eq!(answer.body["error"]["fields"]["shape"], "kinds_required");
    let shape = json!({ "kind": "media", "kinds": ["image"], "many": true });
    let answer = site
        .post(
            &path,
            json!({ "key": "pictures", "name": "Pictures", "shape": shape }),
        )
        .await;
    assert_eq!(answer.status, 201, "{answer:?}");

    let entry = |ids: Value| json!({ "type": "article", "document": { "pictures": ids } });
    for wrong in [
        &paper["id"],
        &json!("0199f000-0000-7000-8000-000000000001"),
        &json!("x"),
    ] {
        let answer = site.post("/entries", entry(json!([wrong]))).await;
        expect(&answer, 422, "invalid_content");
        assert_eq!(
            answer.body["error"]["problems"][0]["problem"],
            "unknown_file"
        );
    }
    let answer = site.post("/entries", entry(json!([picture["id"]]))).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let written = answer.body["id"].as_str().unwrap().to_owned();

    let path = format!("/media/{}", picture["id"].as_str().unwrap());
    expect(&site.write("DELETE", &path, json!({})).await, 409, "in_use");
    let uses = site.get(&format!("{path}/uses")).await;
    assert_eq!(uses.body["entries"][0]["id"], json!(written));

    let emptied = json!({ "language": "en", "number": 1, "document": {} });
    let answer = site
        .post(&format!("/entries/{written}/document"), emptied)
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(site.shelf.paths("rushwork-media").len(), 2);
    assert_eq!(site.write("DELETE", &path, json!({})).await.status, 204);
    site.test.send_mail().await;
    assert_eq!(site.shelf.paths("rushwork-media"), [stored(&paper["url"])]);
    expect(&site.get(&path).await, 404, "not_found");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_share_picture_stays_and_reaches_websites() {
    let mut site = Site::new().await;
    let picture = site.upload("a.jpg", &photo(20, 10)).await;
    let paper = site.upload("b.pdf", b"%PDF-1.7 b").await;
    let path = format!("/media/{}", picture["id"].as_str().unwrap());
    let words = json!({ "name": "a.jpg", "descriptions": { "en": "A harbour" } });
    assert_eq!(site.write("PATCH", &path, words).await.status, 200);
    let settings = |picture: &Value, at: &Value| {
        json!({ "website": { "changed_at": at, "value": {
            "name": "Shop", "title_pattern": "{title} | Shop", "descriptions": { "en": "News." },
            "share_picture": picture, "search_engines": true,
        } } })
    };
    let nothing = Value::Null;
    let wrong = settings(&paper["id"], &nothing);
    let answer = site.write("PATCH", "/settings", wrong).await;
    assert_eq!(
        answer.body["error"]["fields"]["share_picture"],
        "not_a_picture"
    );
    let right = settings(&picture["id"], &nothing);
    let saved = site.write("PATCH", "/settings", right).await;
    assert_eq!(saved.status, 200, "{saved:?}");
    let refused = site.write("DELETE", &path, json!({})).await;
    expect(&refused, 409, "is_share_picture");

    // The same answer with every key, but only production may be listed.
    let mut keys = Vec::new();
    for (environment, listed) in [("production", true), ("development", false)] {
        let body = json!({ "name": "Website", "kind": "secret", "environment": environment, "drafts": false, "lifetime": "180_days" });
        let key = site.post("/keys", body).await.body["key"]
            .as_str()
            .unwrap()
            .to_owned();
        let answer = site.site_of(&key, "").await;
        assert_eq!(
            answer.body,
            json!({
                "name": "Shop", "title_pattern": "{title} | Shop", "descriptions": { "en": "News." }, "search_engines": listed,
                "share_picture": { "url": picture["url"], "width": 20, "height": 10, "sizes": [], "descriptions": { "en": "A harbour" } },
            })
        );
        let tag = answer.headers["etag"].to_str().unwrap().to_owned();
        assert_eq!(site.site_of(&key, &tag).await.status, 304);
        keys.push(key);
    }
    expect(&site.site_of("rw_nothing", "").await, 401, "key_invalid");

    // Somebody chooses the picture while somebody else deletes it. One of them wins, and the other hears it.
    let empty = settings(&nothing, &saved.body["website"]["changed_at"]);
    let emptied = site.write("PATCH", "/settings", empty).await;
    let at = &emptied.body["website"]["changed_at"];
    let (mut one, mut two) = (site.owner.clone(), site.owner.clone());
    let (place, file) = (
        format!("{}/settings", site.base),
        format!("{}{path}", site.base),
    );
    let (chosen, deleted) = tokio::join!(
        one.write("PATCH", &place, settings(&picture["id"], at)),
        two.write("DELETE", &file, json!({})),
    );
    let both = (chosen.status.as_u16(), deleted.status.as_u16());
    assert!([(200, 409), (422, 204)].contains(&both), "{both:?}");
    let answer = site.site_of(&keys[0], "").await;
    assert_eq!(
        answer.body["share_picture"].is_null(),
        deleted.status == 204
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn names_and_descriptions_change_and_the_address_stays() {
    let mut site = Site::new().await;
    let file = site.upload("a.jpg", &photo(20, 20)).await;
    let path = format!("/media/{}", file["id"].as_str().unwrap());
    let body =
        json!({ "name": "Harbour", "descriptions": { "en": " Boats at night ", "de": "x" } });
    expect(
        &site.write("PATCH", &path, body).await,
        422,
        "invalid_fields",
    );
    let body = json!({ "name": "Harbour", "descriptions": { "en": " Boats at night " } });
    let answer = site.write("PATCH", &path, body).await;
    assert_eq!(
        answer.body["descriptions"],
        json!({ "en": "Boats at night" })
    );
    assert_eq!(
        (&answer.body["name"], &answer.body["url"]),
        (&json!("Harbour"), &file["url"])
    );
    let body = json!({ "name": "Harbour", "url": "https://evil.example" });
    expect(
        &site.write("PATCH", &path, body).await,
        422,
        "invalid_fields",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn what_leads_to_nothing_is_cleaned_up() {
    let mut site = Site::new().await;
    let file = site.upload("a.jpg", &photo(400, 20)).await;
    let (_, place) = site.start("forgotten.pdf", 10).await;
    site.shelf.put(&place, b"%PDF-1.7 x");
    assert_eq!(site.shelf.paths("rushwork-uploads").len(), 2);
    site.test
        .as_owner("update outbox_jobs set run_at = now() where kind = 'tidy_upload'")
        .await;
    site.test.send_mail().await;
    assert!(site.shelf.paths("rushwork-uploads").is_empty());
    assert_eq!(site.test.really("select count(*) from media").await, 1);
    assert_eq!(site.shelf.paths("rushwork-media").len(), 2);

    // The files of an erased project go with it.
    let base = site.base.clone();
    let answer = site
        .owner
        .write("DELETE", &base, json!({ "name": "Example site" }))
        .await;
    assert!(answer.status.is_success(), "{answer:?}");
    site.test
        .as_owner("update projects set erase_at = now() - interval '1 minute'")
        .await;
    site.test
        .as_owner("update outbox_jobs set run_at = now() where kind = 'erase_project'")
        .await;
    site.test.send_mail().await;
    assert!(site.shelf.paths("rushwork-media").is_empty(), "{file}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn without_a_storage_nothing_can_be_uploaded() {
    let (_test, mut owner) = Test::with_owner().await;
    let project = owner.project("Example site").await;
    let path = format!("/projects/{project}/media");
    assert!(owner.get(&path).await.body["most_bytes"].is_null());
    let answer = owner
        .post(&path, json!({ "name": "a.jpg", "bytes": 5 }))
        .await;
    expect(&answer, 409, "no_storage");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_slow_file_holds_up_no_email() {
    // A storage that takes every connection and never answers.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            open.push(stream);
        }
    });
    let test = Test::with(&[
        ("STORAGE_URL", &url),
        ("STORAGE_KEY_ID", "marked-id"),
        ("STORAGE_SECRET_KEY", "marked-storage-secret"),
        ("MEDIA_URL", "https://media.example.com/files"),
    ])
    .await;
    let mut owner = test.set_up().await;
    owner.add_phone().await;
    test.member("member@example.com").await;
    test.send_mail().await;
    let project = owner.project("Example site").await;
    let path = format!("/projects/{project}/media");
    let started = owner
        .post(&path, json!({ "name": "a.jpg", "bytes": 100 }))
        .await;
    assert_eq!(started.status, 201, "{started:?}");
    let id = started.body["id"].as_str().unwrap();
    let sent = owner
        .post(&format!("{path}/{id}/uploaded"), json!({}))
        .await;
    assert_eq!(sent.status, 200, "{sent:?}");

    let before = test.letters().len();
    let forgot = json!({ "email": "member@example.com" });
    let asked = test.browser().post("/auth/password/forgot", forgot).await;
    assert_eq!(asked.status, 202, "{asked:?}");
    let letter = async {
        while test.letters().len() == before {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        () = test.worker.run(std::future::pending()) => unreachable!("nothing stops it"),
        arrived = tokio::time::timeout(std::time::Duration::from_secs(10), letter) => {
            arrived.expect("the letter waits for the file");
        }
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_file_is_found_only_where_something_shows_it() {
    let mut site = Site::new().await;
    let of = json!({ "kind": "collection", "key": "article", "name": "Article" });
    let of = site.post("/types", of).await.body["id"].clone();
    let of = of.as_str().unwrap();
    let field = json!({ "key": "picture", "name": "Picture", "shape": { "kind": "media", "kinds": ["image"] }, "localized": false, "required": false });
    let answer = site.post(&format!("/types/{of}/fields"), field).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let base = site.base.clone();
    site.owner
        .release_types(&site.test, &base, "production")
        .await;

    let shown = site.upload("a.jpg", &photo(900, 600)).await;
    let drafted = site.upload("b.jpg", &photo(20, 10)).await;
    let unused = site.upload("c.jpg", &photo(20, 10)).await;
    let id = |file: &Value| file["id"].as_str().unwrap().to_owned();
    let words = json!({ "name": "Harbour", "descriptions": { "en": "Boats" } });
    let path = format!("/media/{}", id(&shown));
    assert_eq!(site.write("PATCH", &path, words).await.status, 200);

    let mut entries = Vec::new();
    for file in [&shown, &drafted] {
        let body = json!({ "type": "article", "document": { "picture": file["id"] } });
        let made = site.post("/entries", body).await;
        assert_eq!(made.status, 201, "{made:?}");
        entries.push(id(&made.body));
    }
    let place = json!({ "environment": "development", "language": "en", "number": 1 });
    let publish = format!("/entries/{}/publish", entries[0]);
    assert_eq!(site.post(&publish, place).await.status, 200);

    let mut keys = Vec::new();
    for (environment, drafts) in [
        ("production", false),
        ("development", false),
        ("production", true),
    ] {
        let body = json!({ "name": "Website", "kind": "secret", "environment": environment, "drafts": drafts, "lifetime": "180_days" });
        let made = site.post("/keys", body).await;
        keys.push(made.body["key"].as_str().unwrap().to_owned());
    }
    let read = async |site: &mut Site, key: &str, path: &str| {
        let request = Request::get(format!("/delivery/v1/media/{path}"))
            .header(header::HOST, "cms.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {key}"));
        site.owner.send(request.body(Body::empty()).unwrap()).await
    };
    // Published in development, so production does not know it yet.
    let answer = read(&mut site, &keys[0], &id(&shown)).await;
    expect(&answer, 404, "not_found");
    let answer = read(&mut site, &keys[1], &id(&shown)).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(
        answer.body,
        json!({ "id": shown["id"], "kind": "image", "name": "Harbour", "content_type": "image/jpeg", "bytes": shown["bytes"],
                "url": shown["url"], "width": 900, "height": 600, "sizes": shown["sizes"], "description": "Boats" })
    );
    // Only a key for drafts knows files of drafts, and nobody one that nothing shows.
    for (key, file, status) in [
        (&keys[0], &drafted, 404),
        (&keys[1], &drafted, 404),
        (&keys[2], &drafted, 200),
        (&keys[1], &unused, 404),
        (&keys[2], &unused, 404),
    ] {
        let answer = read(&mut site, key, &id(file)).await;
        assert_eq!(answer.status.as_u16(), status, "{answer:?}");
    }
    let place = json!({ "environment": "production", "language": "en", "number": 1 });
    assert_eq!(site.post(&publish, place).await.status, 200);
    assert_eq!(read(&mut site, &keys[0], &id(&shown)).await.status, 200);
    for environment in ["production", "development"] {
        let place = json!({ "environment": environment, "language": "en" });
        let path = format!("/entries/{}/unpublish", entries[0]);
        assert_eq!(site.post(&path, place).await.status, 200);
    }
    for key in &keys[..2] {
        let answer = read(&mut site, key, &id(&shown)).await;
        expect(&answer, 404, "not_found");
    }

    for wrong in ["x", "..", "00000000-0000-0000-0000-000000000000"] {
        let answer = read(&mut site, &keys[1], wrong).await;
        expect(&answer, 404, "not_found");
    }
    for query in ["language=de", "fields=name", "x=1"] {
        let path = format!("{}?{query}", id(&shown));
        let answer = read(&mut site, &keys[1], &path).await;
        expect(&answer, 422, "invalid_fields");
    }
    // A key of another project looks in its own.
    let other = site.owner.project("Other").await;
    let body = json!({ "name": "Website", "kind": "secret", "environment": "production", "drafts": true, "lifetime": "180_days" });
    let path = format!("/projects/{other}/keys");
    let made = site.owner.post(&path, body).await;
    let key = made.body["key"].as_str().unwrap().to_owned();
    let answer = read(&mut site, &key, &id(&drafted)).await;
    expect(&answer, 404, "not_found");
}
