//! Uploads, the check of each file, and what may be deleted.
//! Run with: cargo test --test media -- --ignored

mod common;

use std::io::Cursor;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::{Answer, Browser, Scanner, Shelf, Test};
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
        Self::with(&[]).await
    }

    async fn with(more: &[(&str, &str)]) -> Self {
        let (shelf, url) = Shelf::start().await;
        let mut settings = vec![
            ("STORAGE_URL", url.as_str()),
            ("STORAGE_KEY_ID", "marked-id"),
            ("STORAGE_SECRET_KEY", "marked-storage-secret"),
            ("MEDIA_URL", "https://media.example.com/files"),
            ("MEDIA_MAX_MB", "1"),
        ];
        settings.extend(more);
        let test = Test::with(&settings).await;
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

    /// A type with one picture, released to this environment, and an empty entry of it.
    async fn article(&mut self, environment: &str) -> String {
        let of = json!({ "kind": "collection", "key": "article", "name": "Article" });
        let of = self.post("/types", of).await.body["id"].clone();
        let field = json!({ "key": "picture", "name": "Picture", "shape": { "kind": "media", "kinds": ["image"] }, "localized": false, "required": false });
        let path = format!("/types/{}/fields", of.as_str().unwrap());
        assert_eq!(self.post(&path, field).await.status, 201);
        if environment != "development" {
            let base = self.base.clone();
            self.owner
                .release_types(&self.test, &base, environment)
                .await;
        }
        let entry = json!({ "type": "article", "document": {} });
        let made = self.post("/entries", entry).await;
        assert_eq!(made.status, 201, "{made:?}");
        made.body["id"].as_str().unwrap().to_owned()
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

/// Where a file lies. `https://media.example.com/files/...` is what the storage has in the public bucket.
fn stored(url: &Value) -> String {
    let url = url.as_str().unwrap();
    if let Some(key) = url.strip_prefix("https://media.example.com/files/") {
        return format!("/rushwork-media/{key}");
    }
    let url = url::Url::parse(url).unwrap();
    let query = url.query().unwrap();
    assert!(query.contains("X-Amz-Expires=1800") && query.contains("X-Amz-Signature="));
    url.path().to_owned()
}

fn id(thing: &Value) -> String {
    thing["id"].as_str().unwrap().to_owned()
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
    let url = stored(&file["url"]);
    assert!(url.ends_with("/hafen-gro-e-1.jpg"), "{url}");
    let sizes = file["sizes"].as_array().unwrap();
    let widths: Vec<_> = sizes.iter().map(|size| size["width"].clone()).collect();
    assert_eq!(widths, [json!(320), json!(640)]);

    for url in sizes.iter().map(|size| &size["url"]).chain([&file["url"]]) {
        let (bytes, headers) = site.shelf.get(&stored(url)).unwrap();
        assert!(bytes.starts_with(b"\xFF\xD8\xFF"));
        assert!(!bytes.windows(7).any(|part| part == b"<script"));
        assert_eq!(headers["content-type"], "image/jpeg");
        assert_eq!(headers["cache-control"], "private, max-age=1800");
    }
    assert_eq!(file["visibility"], "private");
    assert_eq!(file["checksum"].as_str().unwrap().len(), 64);
    assert!(site.shelf.paths("rushwork-media").is_empty());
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
    assert!(site.shelf.paths("rushwork-private").is_empty());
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
    assert_eq!(site.write("DELETE", &path, json!({})).await.status, 204);
    site.test.send_mail().await;
    // It waits in the trash, where nobody can choose it.
    assert_eq!(site.shelf.paths("rushwork-private").len(), 2);
    assert_eq!(site.names("").await, ["b.pdf"]);
    assert_eq!(site.names("trash=true").await, ["a.jpg"]);
    let answer = site.post("/entries", entry(json!([picture["id"]]))).await;
    expect(&answer, 422, "invalid_content");
    let erased = site.post(&format!("{path}/erase"), json!({})).await;
    assert_eq!(erased.status, 204, "{erased:?}");
    site.test.send_mail().await;
    assert_eq!(
        site.shelf.paths("rushwork-private"),
        [stored(&paper["url"])]
    );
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
    let picture = site.get(&path).await.body;
    assert_eq!(picture["visibility"], "public", "everyone sees it");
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
        (&answer.body["name"], stored(&answer.body["url"])),
        (&json!("Harbour"), stored(&file["url"]))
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
    assert_eq!(site.shelf.paths("rushwork-private").len(), 2);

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
    assert!(site.shelf.paths("rushwork-private").is_empty(), "{file}");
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
    let shown = site.get(&path).await.body;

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
                "url": shown["url"], "width": 900, "height": 600, "sizes": shown["sizes"], "poster": null, "seconds": null,
                "description": "Boats", "caption": null })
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

/// Newer versions no longer show the file, so it could be deleted. The plan still holds the version that did.
#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_plan_whose_file_is_gone_says_so_and_stops() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let picture = site.upload("a.jpg", &photo(20, 20)).await;
    let save = |number: i32, document: Value| json!({ "language": "en", "number": number, "document": document });
    let path = format!("/entries/{entry}/document");
    let shown = save(1, json!({ "picture": picture["id"] }));
    assert_eq!(site.post(&path, shown).await.status, 200);
    let at = time::OffsetDateTime::now_utc() + time::Duration::minutes(5);
    let at = at
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let plan = json!({ "environment": "development", "language": "en", "action": "publish", "number": 2, "at": at });
    let planned = site.post(&format!("/entries/{entry}/plans"), plan).await;
    assert_eq!(planned.status, 201, "{planned:?}");
    assert_eq!(site.post(&path, save(2, json!({}))).await.status, 200);
    let file = format!("/media/{}", picture["id"].as_str().unwrap());
    assert!(
        site.write("DELETE", &file, json!({}))
            .await
            .status
            .is_success()
    );

    site.test
        .as_owner("update planned_changes set run_at = now() - interval '1 second'")
        .await;
    site.test
        .as_owner(
            "update outbox_jobs set run_at = now() - interval '1 second' where kind = 'run_plan'",
        )
        .await;
    site.test.send_mail().await;
    let plans = site.get("/plans").await;
    assert_eq!(
        plans.body["plans"][0]["failed"], "invalid_content",
        "{plans:?}"
    );
}

impl Site {
    async fn say(&mut self, file: &str, what: &str, body: Value) -> Answer {
        self.post(&format!("/media/{file}/{what}"), body).await
    }

    async fn show(&mut self, file: &str) -> Value {
        self.get(&format!("/media/{file}")).await.body
    }

    async fn delete(&mut self, path: &str) -> Answer {
        self.write("DELETE", path, json!({})).await
    }

    /// Saves this file as the picture of the entry, and publishes it.
    async fn publish(&mut self, entry: &str, number: i32, file: &str, place: &str) -> Answer {
        let document =
            json!({ "language": "en", "number": number, "document": { "picture": file } });
        let saved = self
            .post(&format!("/entries/{entry}/document"), document)
            .await;
        assert_eq!(saved.status, 200, "{saved:?}");
        self.publish_again(entry, number + 1, place).await
    }

    async fn publish_again(&mut self, entry: &str, number: i32, place: &str) -> Answer {
        let publish = json!({ "environment": place, "language": "en", "number": number });
        self.post(&format!("/entries/{entry}/publish"), publish)
            .await
    }

    async fn unpublish(&mut self, entry: &str, place: &str) {
        let place = json!({ "environment": place, "language": "en" });
        let answer = self
            .post(&format!("/entries/{entry}/unpublish"), place)
            .await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    /// Uploads new content for a file, and gives it to the file.
    async fn replace(&mut self, file: &str, name: &str, bytes: &[u8]) -> Answer {
        let body = json!({ "name": name, "bytes": bytes.len(), "replaces": file });
        let started = self.post("/media", body).await;
        assert_eq!(started.status, 201, "{started:?}");
        let url = url::Url::parse(started.body["url"].as_str().unwrap()).unwrap();
        self.shelf.put(url.path(), bytes);
        let upload = id(&started.body);
        self.check(&upload).await;
        self.say(file, "replace", json!({ "with": upload })).await
    }

    async fn folder(&mut self, name: &str, parent: Option<&str>) -> Answer {
        let body = json!({ "name": name, "parent": parent });
        self.post("/media/folders", body).await
    }

    async fn bulk(&mut self, body: Value) -> Answer {
        self.post("/media/bulk", body).await
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn publishing_opens_a_file_and_closing_ends_its_address() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let file = site.upload("a.jpg", &photo(400, 300)).await;
    let (file_id, first) = (id(&file), stored(&file["url"]));
    assert!(first.starts_with("/rushwork-private/"));

    let answer = site.publish(&entry, 1, &file_id, "development").await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let open = site.show(&file_id).await;
    assert_eq!(open["visibility"], "public");
    let second = stored(&open["url"]);
    let (_, headers) = site.shelf.get(&second).unwrap();
    assert_eq!(
        headers["cache-control"],
        "public, max-age=31536000, immutable"
    );
    site.test.send_mail().await;
    assert!(site.shelf.paths("rushwork-private").is_empty());
    assert_eq!(site.shelf.paths("rushwork-media").len(), 2);

    let closed = json!({ "visibility": "private" });
    let answer = site.say(&file_id, "visibility", closed.clone()).await;
    expect(&answer, 409, "is_live");
    let uses = site.get(&format!("/media/{file_id}/uses")).await.body;
    assert_eq!(uses["live_in"], json!(["development"]));
    assert_eq!(uses["is_share_picture"], false);
    site.unpublish(&entry, "development").await;
    let answer = site.say(&file_id, "visibility", closed).await;
    assert_eq!(answer.body["visibility"], "private", "{answer:?}");
    site.test.send_mail().await;
    assert!(site.shelf.paths("rushwork-media").is_empty());

    // The old address does not come back when it is opened again.
    let answer = site
        .say(&file_id, "visibility", json!({ "visibility": "public" }))
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_ne!(stored(&answer.body["url"]), second);
    let events = site.get(&format!("/media/{file_id}/activity")).await.body;
    let events = events["events"].as_array().unwrap();
    let words: Vec<_> = events.iter().map(|event| &event["action"]).collect();
    assert_eq!(
        words,
        ["media.made_public", "media.made_private", "media.uploaded"]
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn nothing_is_published_while_its_files_are_not_public() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let file = id(&site.upload("a.jpg", &photo(20, 20)).await);
    site.shelf.slow_copies(true);
    let answer = site.publish(&entry, 1, &file, "development").await;
    expect(&answer, 409, "files_not_ready");
    let live =
        "select (select count(*) from published_documents) + (select count(*) from published_media)
                + (select count(*) from media where visibility = 'public')";
    assert_eq!(site.test.really(live).await, 0);
    // The copy goes on alone, and the next try takes it.
    site.shelf.slow_copies(false);
    let copied = "select count(*) from media_moves where copied";
    for _ in 0..100 {
        if site.test.really(copied).await > 0 {
            break;
        }
        common::wait(50).await;
    }
    let answer = site.publish_again(&entry, 2, "development").await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(site.shelf.paths("rushwork-media").len(), 1);

    // A copy that nothing took is erased.
    let other = site.upload("b.jpg", &photo(20, 20)).await;
    site.test
        .as_owner("insert into media_moves (project_id, folder, from_folder, public, files, copied, ends_at)
                   select project_id, repeat('ab', 16), folder, true, array[project_id || '/' || repeat('ab', 16) || '/b.jpg'], true, now()
                   from media where name = 'b.jpg'")
        .await;
    let left = stored(&other["url"]);
    let folder = left.rsplit('/').nth(1).unwrap();
    let left = left
        .replace(folder, &"ab".repeat(16))
        .replace("-private/", "-media/");
    site.shelf.put(&left, b"copy");
    let moves = rushwork::modules::media::moves::end;
    let whose = site
        .test
        .as_owner("select project_id from media limit 1")
        .await;
    let whose: uuid::Uuid = sqlx::Row::get(&whose[0], 0);
    moves(&site.test.database, whose.into(), &"ab".repeat(16))
        .await
        .unwrap();
    site.test.send_mail().await;
    assert!(site.shelf.get(&left).is_none());
    assert!(site.shelf.get(&stored(&other["url"])).is_some());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_planned_publication_and_a_release_open_files_too() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let file = id(&site.upload("a.jpg", &photo(20, 20)).await);
    let document = json!({ "language": "en", "number": 1, "document": { "picture": file } });
    let path = format!("/entries/{entry}/document");
    assert_eq!(site.post(&path, document).await.status, 200);
    let at = time::OffsetDateTime::now_utc() + time::Duration::minutes(5);
    let at = at
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let plan = json!({ "environment": "development", "language": "en", "action": "publish", "number": 2, "at": at });
    let planned = site.post(&format!("/entries/{entry}/plans"), plan).await;
    assert_eq!(planned.status, 201, "{planned:?}");
    assert_eq!(site.show(&file).await["visibility"], "private");
    site.test
        .as_owner("update planned_changes set run_at = now() - interval '1 second'")
        .await;
    site.test
        .as_owner(
            "update outbox_jobs set run_at = now() - interval '1 second' where kind = 'run_plan'",
        )
        .await;
    site.test.send_mail().await;
    assert_eq!(site.show(&file).await["visibility"], "public");
    let live = "select count(*) from published_media";
    assert_eq!(site.test.really(live).await, 1);
}

/// One field is private, and the other stays away until somebody ticks a box. Websites get neither file.
#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn publishing_opens_no_file_that_websites_do_not_get() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let of = site.get("/types").await.body["types"][0]["id"].clone();
    let fields = format!("/types/{}/fields", of.as_str().unwrap());
    let picture = json!({ "kind": "media", "kinds": ["image"] });
    let when = json!({ "visible_when": { "field": "ready", "is": true } });
    for (key, shape, settings) in [
        ("contract", picture.clone(), json!({ "private": true })),
        ("ready", json!({ "kind": "yes_no" }), json!({})),
        ("later", picture, when),
    ] {
        let field = json!({ "key": key, "name": key, "shape": shape, "settings": settings });
        let answer = site.post(&fields, field).await;
        assert_eq!(answer.status, 201, "{answer:?}");
    }
    let base = site.base.clone();
    site.owner
        .release_types(&site.test, &base, "production")
        .await;
    let mut files = Vec::new();
    for name in ["picture.jpg", "contract.jpg", "later.jpg"] {
        files.push(id(&site.upload(name, &photo(20, 20)).await));
    }
    let document = json!({ "picture": files[0], "contract": files[1], "later": files[2] });
    let save = json!({ "language": "en", "number": 1, "document": document });
    let path = format!("/entries/{entry}/document");
    assert_eq!(site.post(&path, save).await.status, 200);
    let answer = site.publish_again(&entry, 2, "development").await;
    assert_eq!(answer.status, 200, "{answer:?}");

    let to = site.owner.environment(&base, "production").await;
    let promotions = format!("/environments/{to}/promotions");
    let mut start = json!({ "from": "development", "entries": [entry] });
    let summary = site
        .post(&format!("{promotions}/check"), start.clone())
        .await;
    assert_eq!(summary.body["problems"], json!([]), "{summary:?}");
    start["id"] = json!(uuid::Uuid::now_v7());
    start["seen"] = summary.body["seen"].clone();
    let started = site.post(&promotions, start).await;
    assert_eq!(started.status, 202, "{started:?}");
    site.test.send_mail().await;

    let live = "select count(*) from published_media";
    assert_eq!(site.test.really(live).await, 2, "one in each environment");
    let mut seen = Vec::new();
    for file in &files {
        seen.push(site.show(file).await["visibility"].clone());
    }
    assert_eq!(seen, ["public", "private", "private"]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_trash_hides_a_file_and_gives_it_back() {
    let mut site = Site::new().await;
    let file = id(&site.upload("a.jpg", &photo(20, 20)).await);
    let open = json!({ "visibility": "public" });
    assert_eq!(site.say(&file, "visibility", open).await.status, 200);
    site.test.send_mail().await;
    let path = format!("/media/{file}");
    expect(
        &site.say(&file, "restore", json!({})).await,
        404,
        "not_found",
    );
    expect(&site.say(&file, "erase", json!({})).await, 404, "not_found");
    assert_eq!(site.delete(&path).await.status, 204);
    site.test.send_mail().await;
    assert!(
        site.shelf.paths("rushwork-media").is_empty(),
        "nobody can open it by its old address"
    );
    let deleted = site.show(&file).await;
    assert_eq!(deleted["visibility"], "private");
    assert!(deleted["erase_at"].is_string());
    let words = json!({ "name": "b.jpg" });
    expect(&site.write("PATCH", &path, words).await, 404, "not_found");
    expect(&site.get(&format!("{path}/file")).await, 404, "not_found");

    let back = site.say(&file, "restore", json!({})).await;
    assert_eq!(back.body["deleted_at"], Value::Null, "{back:?}");
    assert_eq!(site.names("").await, ["a.jpg"]);
    // Its time in the trash ends without it.
    site.test
        .as_owner("update outbox_jobs set run_at = now() where kind = 'erase_media'")
        .await;
    site.test.send_mail().await;
    assert_eq!(site.shelf.paths("rushwork-private").len(), 1);

    assert_eq!(site.delete(&path).await.status, 204);
    site.test
        .as_owner("update media set erase_at = now() - interval '1 minute'")
        .await;
    site.test
        .as_owner(
            "update outbox_jobs set run_at = now() where kind = 'erase_media' and done_at is null",
        )
        .await;
    site.test.send_mail().await;
    assert!(site.shelf.paths("rushwork-private").is_empty());
    assert_eq!(site.test.really("select count(*) from media").await, 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn new_content_keeps_the_file_and_the_old_one_for_a_while() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let first = site.upload("a.jpg", &photo(400, 300)).await;
    let file = id(&first);
    let words = json!({ "name": "Harbour", "descriptions": { "en": "Boats" }, "tags": ["Night"] });
    let path = format!("/media/{file}");
    assert_eq!(site.write("PATCH", &path, words).await.status, 200);

    let other = site.replace(&file, "b.pdf", b"%PDF-1.7 b").await;
    expect(&other, 409, "other_kind");
    let new = site.replace(&file, "b.jpg", &photo(500, 200)).await;
    assert_eq!(new.status, 200, "{new:?}");
    assert_eq!(
        (&new.body["id"], &new.body["name"], &new.body["width"]),
        (&json!(file), &json!("Harbour"), &json!(500))
    );
    assert_eq!(new.body["tags"], json!(["night"]));
    assert_ne!(stored(&new.body["url"]), stored(&first["url"]));
    assert_eq!(
        site.names("").await,
        ["Harbour"],
        "uploads for it stay hidden"
    );
    let versions = site.get(&format!("{path}/versions")).await.body;
    let old = &versions["versions"][0];
    assert_eq!(
        (&old["width"], &old["visibility"]),
        (&json!(400), &json!("private"))
    );
    let old = id(old);

    // Published now, so its next content is public from the start, and so is what comes back.
    let answer = site.publish(&entry, 1, &file, "development").await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let third = site.replace(&file, "c.jpg", &photo(600, 100)).await;
    assert_eq!(third.body["visibility"], "public", "{third:?}");
    assert!(stored(&third.body["url"]).starts_with("/rushwork-media/"));
    let back = site
        .post(&format!("{path}/versions/{old}/restore"), json!({}))
        .await;
    assert_eq!(
        (&back.body["width"], &back.body["visibility"]),
        (&json!(400), &json!("public")),
        "{back:?}"
    );
    site.test.send_mail().await;
    let versions = site.get(&format!("{path}/versions")).await.body;
    let versions = versions["versions"].as_array().unwrap().clone();
    let widths: Vec<_> = versions.iter().map(|old| old["width"].clone()).collect();
    assert_eq!(widths, [json!(600), json!(500)]);
    // The three contents have two files each. The PDF that did not fit goes after a day.
    let all = site.shelf.paths("rushwork-media").len() + site.shelf.paths("rushwork-private").len();
    assert_eq!(all, 7, "{:?}", site.shelf.paths("rushwork-private"));

    // Erasing one closes its address at once. The other goes when its time is over.
    let gone = stored(&versions[0]["url"]);
    let answer = site
        .delete(&format!("{path}/versions/{}", id(&versions[0])))
        .await;
    assert_eq!(answer.status, 204, "{answer:?}");
    site.test.send_mail().await;
    assert!(site.shelf.get(&gone).is_none());
    site.test
        .as_owner("update media_versions set erase_at = now()")
        .await;
    site.test
        .as_owner("update outbox_jobs set run_at = now() where kind = 'erase_version'")
        .await;
    site.test.send_mail().await;
    assert_eq!(site.shelf.paths("rushwork-media").len(), 2);

    // With the file go its earlier versions and uploads that were meant for it.
    site.unpublish(&entry, "development").await;
    let empty = json!({ "language": "en", "number": 2, "document": {} });
    let saved = site
        .post(&format!("/entries/{entry}/document"), empty)
        .await;
    assert_eq!(saved.status, 200, "{saved:?}");
    site.replace(&file, "d.jpg", &photo(30, 30)).await;
    expect(
        &site.replace(&file, "e.pdf", b"%PDF-1.7 e").await,
        409,
        "other_kind",
    );
    assert_eq!(site.delete(&path).await.status, 204);
    site.test.send_mail().await;
    assert!(site.shelf.paths("rushwork-media").is_empty());
    let erased = site.say(&file, "erase", json!({})).await;
    assert_eq!(erased.status, 204, "{erased:?}");
    site.test.send_mail().await;
    assert!(site.shelf.paths("rushwork-private").is_empty());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn folders_hold_files_and_lose_none() {
    let mut site = Site::new().await;
    let outer = id(&site.folder("Harbour", None).await.body);
    let inner = id(&site.folder(" Night ", Some(&outer)).await.body);
    for (name, parent, field, problem) in [
        ("harbour", None, "name", "taken"),
        ("", None, "name", "required"),
        ("a\u{202e}b", None, "name", "invalid_name"),
        (
            "x",
            Some("0199f000-0000-7000-8000-000000000001"),
            "parent",
            "unknown",
        ),
    ] {
        let answer = site.folder(name, parent).await;
        assert_eq!(answer.body["error"]["fields"][field], problem, "{answer:?}");
    }
    let path = format!("/media/folders/{outer}");
    let circle = json!({ "name": "Harbour", "parent": inner });
    let answer = site.write("PATCH", &path, circle).await;
    assert_eq!(answer.body["error"]["fields"]["parent"], "inside_itself");

    let bytes = b"%PDF-1.7 b";
    let body = json!({ "name": "in.pdf", "bytes": bytes.len(), "folder": inner });
    let started = site.post("/media", body).await;
    let url = url::Url::parse(started.body["url"].as_str().unwrap()).unwrap();
    site.shelf.put(url.path(), bytes);
    let inside = id(&started.body);
    assert_eq!(site.check(&inside).await["folder"], json!(inner));
    let out = id(&site.upload("out.pdf", bytes).await);
    assert_eq!(site.names(&format!("folder={inner}")).await, ["in.pdf"]);
    assert_eq!(site.names("unfiled=true").await, ["out.pdf"]);
    let moved = json!({ "action": "move", "ids": [out, inside], "folder": outer });
    let answer = site.bulk(moved).await;
    assert_eq!(
        answer.body["done"].as_array().unwrap().len(),
        2,
        "{answer:?}"
    );
    let tree = site.get("/media/folders").await.body;
    assert_eq!(tree["folders"][0]["files"], 2);
    assert_eq!(
        (
            &tree["counts"]["all"],
            &tree["counts"]["file"],
            &tree["counts"]["unfiled"]
        ),
        (&json!(2), &json!(2), &json!(0))
    );

    // What is in a folder moves up, also from the trash.
    let back = json!({ "action": "move", "ids": [out, inside], "folder": inner });
    assert_eq!(site.bulk(back).await.status, 200);
    assert_eq!(site.delete(&format!("/media/{out}")).await.status, 204);
    let same = id(&site.folder("Night", None).await.body);
    let clash = site.delete(&path).await;
    expect(&clash, 409, "same_name_above");
    assert_eq!(
        site.delete(&format!("/media/folders/{same}")).await.status,
        204
    );
    assert_eq!(
        site.delete(&format!("/media/folders/{inner}")).await.status,
        204
    );
    assert_eq!(site.names(&format!("folder={outer}")).await, ["in.pdf"]);
    let back = site.say(&out, "restore", json!({})).await;
    assert_eq!(back.body["folder"], json!(outer), "{back:?}");

    // Two people move two folders into each other at the same moment. Only one can.
    let other = id(&site.folder("Other", None).await.body);
    let (mut one, mut two) = (site.owner.clone(), site.owner.clone());
    let place = |folder: &str| format!("{}/media/folders/{folder}", site.base);
    let (first, second) = (place(&outer), place(&other));
    let (first, second) = tokio::join!(
        one.write(
            "PATCH",
            &first,
            json!({ "name": "Harbour", "parent": other })
        ),
        two.write(
            "PATCH",
            &second,
            json!({ "name": "Other", "parent": outer })
        ),
    );
    let mut both = [first.status.as_u16(), second.status.as_u16()];
    both.sort_unstable();
    assert_eq!(both, [200, 422]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn many_files_change_at_once_and_each_one_answers_for_itself() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let mut files = Vec::new();
    for name in ["b.jpg", "a.jpg", "c.jpg"] {
        files.push(id(&site.upload(name, &photo(20, 20)).await));
    }
    let shown = json!({ "language": "en", "number": 1, "document": { "picture": files[0] } });
    let saved = site
        .post(&format!("/entries/{entry}/document"), shown)
        .await;
    assert_eq!(saved.status, 200, "{saved:?}");
    let nobody = "0199f000-0000-7000-8000-000000000001";
    let tagged = json!({ "action": "add_tags", "ids": [files[0], files[1], nobody], "tags": ["Night  sky", "boats"] });
    let answer = site.bulk(tagged).await;
    assert_eq!(
        answer.body["refused"],
        json!([{ "id": nobody, "problem": "not_found" }])
    );
    assert_eq!(
        site.names("tag=Night%20sky&sort=name").await,
        ["a.jpg", "b.jpg"]
    );
    let less = json!({ "action": "remove_tags", "ids": [files[1]], "tags": ["boats"] });
    assert_eq!(site.bulk(less).await.status, 200);
    assert_eq!(site.names("tag=boats").await, ["b.jpg"]);
    let tags = site.get("/media/folders").await.body["tags"].clone();
    assert_eq!(
        tags,
        json!([{ "name": "night sky", "files": 2 }, { "name": "boats", "files": 1 }])
    );

    let answer = site.bulk(json!({ "action": "trash", "ids": files })).await;
    assert_eq!(
        answer.body["refused"],
        json!([{ "id": files[0], "problem": "in_use" }])
    );
    assert_eq!(site.names("").await, ["b.jpg"]);
    let answer = site
        .bulk(json!({ "action": "restore", "ids": files }))
        .await;
    assert_eq!(
        answer.body["done"].as_array().unwrap().len(),
        2,
        "{answer:?}"
    );
    let many: Vec<_> = (0..101).map(|_| uuid::Uuid::now_v7()).collect();
    for (body, field, problem) in [
        (json!({ "action": "trash", "ids": [] }), "ids", "required"),
        (json!({ "action": "trash", "ids": many }), "ids", "too_many"),
        (
            json!({ "action": "add_tags", "ids": [files[0]] }),
            "tags",
            "required",
        ),
        (
            json!({ "action": "add_tags", "ids": [files[0]], "tags": ["a,b"] }),
            "tags",
            "invalid_tag",
        ),
        (
            json!({ "action": "move", "ids": [files[0]], "folder": nobody }),
            "folder",
            "unknown",
        ),
    ] {
        let answer = site.bulk(body).await;
        assert_eq!(answer.body["error"]["fields"][field], problem, "{answer:?}");
    }

    // Pages go on where the last one ended, in every order.
    for (sort, first) in [("newest", "c.jpg"), ("name", "a.jpg"), ("largest", "c.jpg")] {
        let all = site.names(&format!("sort={sort}")).await;
        assert_eq!((all.len(), all[0].as_str()), (3, first), "{sort}");
        let answer = site.get(&format!("/media?sort={sort}")).await.body;
        let after = id(&answer["media"][0]);
        let rest = site.names(&format!("sort={sort}&after={after}")).await;
        assert_eq!(rest, all[1..], "{sort}");
    }
    for wrong in [
        "kinds=toString",
        "kinds=image,x",
        "sort=x",
        "folder=x",
        "ids=x",
    ] {
        let answer = site.get(&format!("/media?{wrong}")).await;
        assert_eq!(answer.status, 400, "{wrong}: {answer:?}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn several_files_come_in_one_zip() {
    let mut site = Site::with(&[("MEDIA_MAX_MB", "10")]).await;
    // The server gets it from the storage in several pieces.
    let mut large = b"%PDF-1.7 ".to_vec();
    large.extend((0..9 * 1024 * 1024u32).map(|at| (at % 251) as u8));
    let long = id(&site.upload("Long.pdf", &large).await);
    let path = format!("{}/media/zip?ids={long}", site.base);
    let (status, _, zip) = site.owner.download(&path).await;
    assert_eq!(status, 200);
    let start = 30 + "Long.pdf".len();
    assert!(zip[start..start + large.len()] == large);

    let mut files = Vec::new();
    for bytes in [&b"%PDF-1.7 one"[..], b"%PDF-1.7 second"] {
        files.push(id(&site.upload("Prices.pdf", bytes).await));
    }
    let path = format!("{}/media/zip?ids={}", site.base, files.join(","));
    let (status, headers, zip) = site.owner.download(&path).await;
    assert_eq!(status, 200);
    assert_eq!(headers["content-type"], "application/zip");
    let disposition = headers["content-disposition"].to_str().unwrap();
    assert!(disposition.starts_with("attachment; filename=\"example-site"));
    let has = |text: &[u8]| zip.windows(text.len()).filter(|part| *part == text).count();
    assert_eq!((has(b"%PDF-1.7 one"), has(b"%PDF-1.7 second")), (1, 1));
    // Once before the file, and once in the list at the end.
    assert_eq!((has(b"Prices.pdf"), has(b"Prices (2).pdf")), (2, 2));

    let single = site.get(&format!("/media/{}/file", files[0])).await;
    assert_eq!(single.status, 303);
    let address = single.headers["location"].to_str().unwrap();
    assert!(
        address.contains("response-content-disposition=attachment%3B%20filename%3D%22Prices.pdf")
    );
    assert!(address.contains("X-Amz-Signature="));
    assert_eq!(
        site.delete(&format!("/media/{}", files[0])).await.status,
        204
    );
    let answer = site
        .get(&format!("/media/zip?ids={}", files.join(",")))
        .await;
    expect(&answer, 404, "not_found");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_upload_from_before_the_update_becomes_private_like_every_other() {
    let mut site = Site::new().await;
    let bytes = b"%PDF-1.7 on its way";
    let (file, place) = site.start("Prices.pdf", bytes.len()).await;
    site.shelf.put(&place, bytes);
    // The update makes every row public that exists by then.
    let old = "update media set visibility = 'public' returning 1";
    assert_eq!(site.test.as_owner(old).await.len(), 1);
    let done = site.check(&file).await;
    assert_eq!(
        (&done["state"], &done["visibility"]),
        (&json!("ready"), &json!("private"))
    );
    let url = url::Url::parse(done["url"].as_str().unwrap()).unwrap();
    assert!(url.path().starts_with("/rushwork-private/"), "{url}");
    assert_eq!(site.shelf.get(url.path()).unwrap().0, bytes);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_large_file_goes_in_parts_and_only_as_a_whole() {
    let mut site = Site::with(&[("MEDIA_MAX_MB", "100")]).await;
    const PART: usize = 16 * 1024 * 1024;
    let mut film = vec![7u8; PART * 4 + 5];
    film[..12].copy_from_slice(b"\0\0\0\x20ftypisom");
    let start = json!({ "name": "Film.mp4", "bytes": film.len() });
    let started = site.post("/media", start.clone()).await;
    assert!(started.body["url"].is_null());
    assert_eq!(started.body["parts"], json!({ "count": 5, "bytes": PART }));
    let file = id(&started.body);
    for (number, part) in film.chunks(PART).enumerate().skip(1) {
        let asked = site
            .say(&file, "parts", json!({ "number": number + 1 }))
            .await;
        let url = url::Url::parse(asked.body["url"].as_str().unwrap()).unwrap();
        let query = url.query().unwrap();
        assert!(
            query.contains(&format!("partNumber={}", number + 1))
                && query.contains("uploadId=one%2Btwo")
        );
        site.shelf.put_part(&url, part).await;
    }
    for wrong in [0, 6] {
        let answer = site.say(&file, "parts", json!({ "number": wrong })).await;
        expect(&answer, 422, "invalid_fields");
    }
    // The first one is missing.
    assert_eq!(site.check(&file).await["problem"], "incomplete");
    expect(
        &site.say(&file, "parts", json!({ "number": 1 })).await,
        409,
        "not_in_parts",
    );

    let started = site.post("/media", start).await;
    let file = id(&started.body);
    for (number, part) in film.chunks(PART).enumerate() {
        let asked = site
            .say(&file, "parts", json!({ "number": number + 1 }))
            .await;
        let url = url::Url::parse(asked.body["url"].as_str().unwrap()).unwrap();
        site.shelf.put_part(&url, part).await;
    }
    let done = site.check(&file).await;
    assert_eq!(
        (&done["state"], &done["kind"]),
        (&json!("ready"), &json!("video")),
        "{done}"
    );
    let (bytes, _) = site.shelf.get(&stored(&done["url"])).unwrap();
    assert!(bytes == film);

    // Stopping one leaves nothing behind, and its place is free at once.
    let started = site
        .post("/media", json!({ "name": "b.mp4", "bytes": film.len() }))
        .await;
    let file = id(&started.body);
    // The one from above that missed a part goes after a day.
    assert_eq!(site.shelf.unfinished(), 2);
    assert_eq!(site.delete(&format!("/media/{file}")).await.status, 204);
    site.test.send_mail().await;
    assert_eq!(site.shelf.unfinished(), 1);
    expect(&site.get(&format!("/media/{file}")).await, 404, "not_found");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn with_a_scanner_only_clean_files_are_ready() {
    let (scanner, address) = Scanner::start().await;
    let mut site = Site::with(&[("CLAMAV_ADDRESS", &address)]).await;
    assert_eq!(site.get("/media").await.body["scans"], true);
    scanner.say(Some("stream: Win.Test.EICAR_HDB-1 FOUND\0"));
    for (name, bytes) in [("a.jpg", photo(20, 20)), ("b.pdf", b"%PDF-1.7 b".to_vec())] {
        let file = site.upload(name, &bytes).await;
        assert_eq!(
            (&file["state"], &file["problem"]),
            (&json!("refused"), &json!("infected"))
        );
        // It saw the file as it was sent, and not as it was written again.
        assert!(scanner.given.lock().unwrap().last() == Some(&bytes));
    }
    scanner.say(Some("stream: Heuristics.Limits.Exceeded.MaxFiles FOUND\0"));
    assert_eq!(
        site.upload("c.pdf", b"%PDF-1.7 c").await["problem"],
        "not_scannable"
    );
    assert!(site.shelf.paths("rushwork-private").is_empty());

    // No answer and an unclear one are no "yes". The file waits, and is not given up.
    for words in [None, Some("stream: OK but not really\0")] {
        scanner.say(words);
        let file = site.upload("d.pdf", b"%PDF-1.7 d").await;
        assert_eq!(
            (&file["state"], &file["waits_for_scanner"]),
            (&json!("checking"), &json!(true))
        );
        assert!(site.names("").await.is_empty());
        site.test
            .as_owner("update outbox_jobs set run_at = now() where kind = 'tidy_upload'")
            .await;
        site.test.send_mail().await;
        scanner.say(Some("stream: OK\0"));
        site.test
            .as_owner("update outbox_jobs set run_at = now() where kind = 'check_media' and done_at is null")
            .await;
        site.test.send_mail().await;
        let done = site.show(&id(&file)).await;
        assert_eq!(done["state"], "ready", "{done}");
        assert!(done["scanned_at"].is_string() && done["waits_for_scanner"] == false);
        assert_eq!(
            site.delete(&format!("/media/{}", id(&file))).await.status,
            204
        );
    }

    // A file from before the scanner that is too much for it stays, and nobody says that it was looked at.
    let old = id(&site.upload("old.pdf", b"%PDF-1.7 old").await);
    site.test
        .as_owner("update media set scanned_at = null where name = 'old.pdf'")
        .await;
    scanner.say(Some("stream: Heuristics.Limits.Exceeded.MaxFiles FOUND\0"));
    site.say(&old, "scan", json!({})).await;
    site.test.send_mail().await;
    let still = site.show(&old).await;
    assert_eq!(
        (
            &still["state"],
            &still["scanned_at"],
            &still["waits_for_scanner"]
        ),
        (&json!("ready"), &json!(null), &json!(false))
    );
    scanner.say(Some("stream: OK\0"));

    // Found later: no website gets it any more, and it does not come back.
    let entry = site.article("development").await;
    let file = id(&site.upload("e.jpg", &photo(20, 20)).await);
    let answer = site.publish(&entry, 1, &file, "development").await;
    assert_eq!(answer.status, 200, "{answer:?}");
    scanner.say(Some("stream: Eicar FOUND\0"));
    let asked = site.say(&file, "scan", json!({})).await;
    assert_eq!(asked.body["waits_for_scanner"], true, "{asked:?}");
    site.test.send_mail().await;
    let found = site.show(&file).await;
    assert_eq!(
        (&found["problem"], &found["visibility"]),
        (&json!("infected"), &json!("private"))
    );
    assert!(found["url"].is_null());
    assert!(site.shelf.paths("rushwork-media").is_empty());
    expect(
        &site.say(&file, "restore", json!({})).await,
        409,
        "infected",
    );
    let body = json!({ "name": "Website", "kind": "secret", "environment": "development", "drafts": true, "lifetime": "180_days" });
    let key = site.post("/keys", body).await.body["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let request = Request::get("/delivery/v1/content/article")
        .header(header::HOST, "cms.example.com")
        .header(header::AUTHORIZATION, format!("Bearer {key}"));
    let answer = site.owner.send(request.body(Body::empty()).unwrap()).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert!(!answer.body.to_string().contains("e.jpg"), "{answer:?}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_archive_is_looked_into_without_unpacking_it() {
    let mut site = Site::new().await;
    let zip = |names: &[&str]| {
        let mut zip = Vec::new();
        let mut list = Vec::new();
        for name in names {
            let at = zip.len() as u32;
            let facts = |bytes: &mut Vec<u8>| {
                for number in [20u16, 1 << 11, 0, 0, 0x21] {
                    bytes.extend(number.to_le_bytes());
                }
                bytes.extend([0; 12]);
                bytes.extend((name.len() as u16).to_le_bytes());
                bytes.extend([0, 0]);
            };
            zip.extend(b"PK\x03\x04");
            facts(&mut zip);
            zip.extend(name.as_bytes());
            list.extend(b"PK\x01\x02");
            list.extend(20u16.to_le_bytes());
            facts(&mut list);
            list.extend([0; 10]);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let (at, size, count) = (zip.len() as u32, list.len() as u32, names.len() as u16);
        zip.extend(list);
        zip.extend(b"PK\x05\x06\0\0\0\0");
        zip.extend([count.to_le_bytes(), count.to_le_bytes()].concat());
        zip.extend(size.to_le_bytes());
        zip.extend(at.to_le_bytes());
        zip.extend([0, 0]);
        zip
    };
    let sheet = ["[Content_Types].xml", "xl/workbook.xml"];
    for (name, bytes, problem) in [
        ("a.zip", zip(&["a.txt", "b/c.txt"]), None),
        ("a.zip", zip(&["../../etc/passwd"]), Some("unsafe_archive")),
        (
            "a.zip",
            b"PK\x03\x04 and nothing more".to_vec(),
            Some("broken_archive"),
        ),
        ("a.xlsx", zip(&sheet), None),
        (
            "a.xlsx",
            zip(&[sheet[0], sheet[1], "xl/vbaProject.bin"]),
            Some("has_macros"),
        ),
        ("a.xlsx", zip(&["a.txt"]), Some("not_an_office_file")),
    ] {
        let file = site.upload(name, &bytes).await;
        assert_eq!(file["problem"], json!(problem), "{name}: {file}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn nobody_overwrites_what_somebody_else_just_wrote() {
    let mut site = Site::new().await;
    let file = site.upload("a.jpg", &photo(20, 20)).await;
    let path = format!("/media/{}", id(&file));
    let words = |name: &str| json!({ "name": name, "captions": { "en": "At night" }, "note": "Ask Kim\nfirst", "tags": ["b", "A"], "revision": file["revision"] });
    let answer = site.write("PATCH", &path, words("One")).await;
    assert_eq!(
        (
            &answer.body["captions"]["en"],
            &answer.body["note"],
            &answer.body["tags"]
        ),
        (
            &json!("At night"),
            &json!("Ask Kim\nfirst"),
            &json!(["a", "b"])
        ),
        "{answer:?}"
    );
    let answer = site.write("PATCH", &path, words("Two")).await;
    expect(&answer, 409, "changed_meanwhile");
    // What is not named stays.
    let answer = site.write("PATCH", &path, json!({ "name": "Three" })).await;
    assert_eq!(answer.body["note"], "Ask Kim\nfirst");
    let changed = "select count(*) from audit_events where action = 'media.changed'";
    assert_eq!(site.test.count(changed).await, 2);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn files_of_another_project_do_not_exist() {
    let mut site = Site::new().await;
    let file = id(&site.upload("a.jpg", &photo(20, 20)).await);
    assert_eq!(
        site.replace(&file, "b.jpg", &photo(30, 30)).await.status,
        200
    );
    let versions = site.get(&format!("/media/{file}/versions")).await.body;
    let version = id(&versions["versions"][0]);
    let folder = id(&site.folder("Harbour", None).await.body);
    let other = site.owner.project("Other").await;
    let base = std::mem::replace(&mut site.base, format!("/projects/{other}"));

    let one = format!("/media/{file}");
    for path in ["", "/uses", "/versions", "/activity", "/file"] {
        let answer = site.get(&format!("{one}{path}")).await;
        expect(&answer, 404, "not_found");
    }
    let open = json!({ "visibility": "public" });
    let name = json!({ "name": "x" });
    for (method, path, body) in [
        ("PATCH", one.clone(), name.clone()),
        ("DELETE", one.clone(), json!({})),
        ("POST", format!("{one}/visibility"), open),
        ("POST", format!("{one}/restore"), json!({})),
        ("POST", format!("{one}/erase"), json!({})),
        ("POST", format!("{one}/uploaded"), json!({})),
        ("POST", format!("{one}/parts"), json!({ "number": 1 })),
        ("POST", format!("{one}/replace"), json!({ "with": file })),
        (
            "POST",
            format!("{one}/versions/{version}/restore"),
            json!({}),
        ),
        ("DELETE", format!("{one}/versions/{version}"), json!({})),
        ("PATCH", format!("/media/folders/{folder}"), name),
        ("DELETE", format!("/media/folders/{folder}"), json!({})),
    ] {
        let answer = site.write(method, &path, body).await;
        expect(&answer, 404, "not_found");
    }
    let answer = site.bulk(json!({ "action": "trash", "ids": [file] })).await;
    assert_eq!(answer.body["refused"][0]["problem"], "not_found");
    let inside = json!({ "name": "a.jpg", "bytes": 5, "folder": folder });
    assert_eq!(
        site.post("/media", inside).await.body["error"]["fields"]["folder"],
        "unknown"
    );
    let instead = json!({ "name": "a.jpg", "bytes": 5, "replaces": file });
    assert_eq!(
        site.post("/media", instead).await.body["error"]["fields"]["replaces"],
        "unknown"
    );
    expect(
        &site.get(&format!("/media/zip?ids={file}")).await,
        404,
        "not_found",
    );
    site.base = base;
    assert_eq!(site.show(&file).await["visibility"], "private");
}

/// Stands in for `rushwork probe`.
async fn probe(answer: Value) -> String {
    use axum::{Json, Router, routing::post};
    let look = async move |body: axum::body::Bytes| {
        assert!(!body.is_empty());
        Json(answer)
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(
        async move { axum::serve(listener, Router::new().route("/look", post(look))).await },
    );
    address
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_video_gets_a_still_picture_or_goes_without_one() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut film = b"\0\0\0\x18ftypisom\0\0\0\0isommp42".to_vec();
    film.extend([0; 100]);
    let mut hidden = photo(640, 360);
    hidden.extend_from_slice(b"<script>alert(1)</script>");
    let good =
        json!({ "seconds": 12, "width": 640, "height": 360, "still": STANDARD.encode(&hidden) });
    let broken = json!({ "seconds": -4, "width": 99_999, "height": 0, "still": STANDARD.encode(b"<svg onload=alert(1)>") });
    for (answer, seconds, has_still) in [(good, json!(12), true), (broken, json!(null), false)] {
        let address = probe(answer).await;
        let mut site = Site::with(&[("PROBE_URL", &address)]).await;
        let file = site.upload("film.mp4", &film).await;
        assert_eq!(
            (&file["state"], &file["kind"]),
            (&json!("ready"), &json!("video")),
            "{file}"
        );
        assert_eq!(file["seconds"], seconds, "{file}");
        assert_eq!(file["poster"].is_string(), has_still, "{file}");
        if has_still {
            // The service is not trusted, so its picture is written again like any other.
            let (still, headers) = site.shelf.get(&stored(&file["poster"])).unwrap();
            assert!(!still.windows(8).any(|part| part == b"<script>"));
            assert_eq!(headers["content-type"], "image/jpeg");
        }
    }
    // Nobody answers there.
    let mut site = Site::with(&[("PROBE_URL", "http://127.0.0.1:9")]).await;
    let file = site.upload("film.mp4", &film).await;
    assert_eq!(
        (&file["state"], &file["poster"]),
        (&json!("ready"), &json!(null))
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn each_right_opens_only_its_own_doors() {
    let mut site = Site::new().await;
    let entry = site.article("development").await;
    let shown = id(&site.upload("shown.jpg", &photo(20, 20)).await);
    let answer = site.publish(&entry, 1, &shown, "development").await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let project = site.base.rsplit('/').next().unwrap().to_owned();
    let free = id(&site.upload("free.jpg", &photo(20, 20)).await);
    let name = json!({ "name": "New name", "descriptions": {}, "captions": {}, "note": "", "tags": [], "revision": 0 });
    let doors = [
        (
            "media.upload",
            "POST",
            "/media".to_owned(),
            json!({ "name": "a.jpg", "bytes": 5 }),
        ),
        (
            "media.edit",
            "POST",
            "/media/folders".to_owned(),
            json!({ "name": "Harbour" }),
        ),
        (
            "media.edit",
            "POST",
            "/media/bulk".to_owned(),
            json!({ "action": "add_tags", "ids": [free], "tags": ["a"] }),
        ),
        ("media.edit", "PATCH", format!("/media/{free}"), name),
        (
            "media.open",
            "POST",
            format!("/media/{free}/visibility"),
            json!({ "visibility": "public" }),
        ),
        (
            "media.replace",
            "POST",
            "/media".to_owned(),
            json!({ "name": "a.jpg", "bytes": 5, "replaces": free }),
        ),
        (
            "media.delete",
            "POST",
            "/media/bulk".to_owned(),
            json!({ "action": "trash", "ids": [free] }),
        ),
        (
            "media.delete",
            "DELETE",
            format!("/media/{free}"),
            json!({}),
        ),
        (
            "media.delete",
            "POST",
            format!("/media/{free}/restore"),
            json!({}),
        ),
        (
            "media.delete",
            "POST",
            format!("/media/{free}/erase"),
            json!({}),
        ),
    ];
    for right in [
        "media.upload",
        "media.edit",
        "media.open",
        "media.replace",
        "media.delete",
    ] {
        let email = format!("{}@example.com", right.replace('.', "-"));
        let mut person = site.test.member(&email).await;
        let role = json!({ "name": email, "description": "", "permissions": ["project.read", "content.read", right] });
        let made = site.post("/roles", role).await;
        assert_eq!(made.status, 201, "{made:?}");
        let role = site.owner.role(&project, &email).await;
        let invited = json!({ "email": email, "role_id": role });
        assert_eq!(site.post("/invitations", invited).await.status, 201);
        let token = json!({ "token": site.test.token().await });
        assert_eq!(person.post("/invitations/accept", token).await.status, 200);

        for (needs, method, path, body) in &doors {
            let answer = person
                .write(method, &format!("{}{path}", site.base), body.clone())
                .await;
            if *needs == right {
                // It may still say that the values are wrong, or that the file is not in the trash.
                assert_ne!(answer.status, 403, "{right} {method} {path} {answer:?}");
            } else {
                expect(&answer, 403, "permission_denied");
            }
        }
        // Everybody who reads the content sees the files.
        assert_eq!(
            person
                .get(&format!("{}/media/{shown}", site.base))
                .await
                .status,
            200
        );
        if right == "media.replace" {
            // A website shows it, so this is like publishing.
            let instead =
                json!({ "name": "b.jpg", "bytes": photo(30, 30).len(), "replaces": shown });
            let started = person.post(&format!("{}/media", site.base), instead).await;
            if started.status == 201 {
                let url = url::Url::parse(started.body["url"].as_str().unwrap()).unwrap();
                site.shelf.put(url.path(), &photo(30, 30));
                let upload = id(&started.body);
                site.check(&upload).await;
                let path = format!("{}/media/{shown}/replace", site.base);
                let answer = person.post(&path, json!({ "with": upload })).await;
                expect(&answer, 403, "permission_denied");
            } else {
                expect(&started, 403, "permission_denied");
            }
        }
    }
    let here = site.show(&shown).await;
    assert_eq!(
        (&here["name"], &here["visibility"]),
        (&json!("shown.jpg"), &json!("public"))
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_update_leaves_old_files_open_and_roles_as_they_were() {
    use sqlx::{Connection, Row};
    let (name, owner_url) = Test::before(18).await;
    let mut owner = sqlx::PgConnection::connect(&owner_url).await.unwrap();
    let old = "
        do $$ declare name text; begin
            foreach name in array array['roles', 'role_permissions', 'apps', 'media'] loop
                execute format('alter table %I no force row level security', name);
            end loop;
        end $$;
        insert into projects (id, slug, name) values ('00000000-0000-0000-0000-000000000001', 'old', 'Old');
        insert into media (project_id, id, name, file_name, folder, state, bytes, kind, content_type, extension) values
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'a', 'a', repeat('a', 32), 'ready', 1000, 'file', 'application/pdf', 'pdf');
        insert into roles (project_id, id, name, owner) select '00000000-0000-0000-0000-000000000001', gen_random_uuid(), name, false
            from unnest(array['Editor', 'Writer', 'Publisher']) name;
        insert into role_permissions (project_id, role_id, permission)
            select project_id, id, word from roles join (values ('Editor', 'media.upload'), ('Editor', 'content.publish'), ('Writer', 'media.upload'),
                ('Publisher', 'content.publish')) as given (role, word) on given.role = name;
        insert into apps (project_id, id, name, permissions, finder, token_hash, removed_at)
            select '00000000-0000-0000-0000-000000000001', gen_random_uuid(), name, permissions, finder, decode(repeat('00', 32), 'hex'), removed
            from (values ('Import', array['media.upload', 'content.publish'], 'aaaaaaaa', null::timestamptz), ('Pictures', array['media.upload'], 'bbbbbbbb', null),
                         ('Gone', array['media.upload'], 'cccccccc', now())) as app (name, permissions, finder, removed);
        do $$ declare name text; begin
            foreach name in array array['roles', 'role_permissions', 'apps', 'media'] loop
                execute format('alter table %I force row level security', name);
            end loop;
        end $$;";
    sqlx::raw_sql(old).execute(&mut owner).await.unwrap();
    rushwork::database::migrate(&owner_url.clone().into())
        .await
        .unwrap();

    let test = Test::on(name, owner_url, &[]).await;
    let files = test
        .as_owner("select visibility || ' ' || (scanned_at is null) || ' ' || revision from media")
        .await;
    let files: Vec<String> = files.iter().map(|row| row.get(0)).collect();
    // Websites use its address, and nobody claims that a scanner saw it.
    assert_eq!(files, ["public true 1"]);
    let rights = test
        .as_owner("select r.name || ' ' || string_agg(p.permission, ' ' order by p.permission) from role_permissions p join roles r on r.id = p.role_id group by r.name order by 1")
        .await;
    let rights: Vec<String> = rights.iter().map(|row| row.get(0)).collect();
    assert_eq!(
        rights,
        [
            "Editor content.publish media.edit media.open media.replace media.upload",
            "Publisher content.publish",
            "Writer media.edit media.replace media.upload",
        ]
    );
    let apps = test
        .as_owner("select name || ' ' || array_to_string(permissions, ' ') from apps order by 1")
        .await;
    let apps: Vec<String> = apps.iter().map(|row| row.get(0)).collect();
    assert_eq!(
        apps,
        [
            "Gone media.upload",
            "Import media.upload content.publish media.edit media.replace media.open",
            "Pictures media.upload media.edit media.replace",
        ]
    );
    let open = "select count(*) from pg_class where relnamespace = 'public'::regnamespace and relrowsecurity and not relforcerowsecurity";
    assert_eq!(test.really(open).await, 0);
}
