//! What a project uses, and what happens at its limits.
//! Run with: cargo test --test usage -- --ignored

mod common;

use std::io::Cursor;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::{Answer, Browser, Shelf, Test};
use rushwork::workers::outbox::{self, Lane};
use serde_json::{Value, json};
use uuid::Uuid;

fn expect(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

async fn with(change: &[(&str, &str)]) -> (Test, Browser, String) {
    let test = Test::with(change).await;
    let mut owner = test.set_up().await;
    owner.add_phone().await;
    test.send_mail().await;
    let project = owner.project("Example site").await;
    (test, owner, project)
}

async fn add_website(browser: &mut Browser, project: &str, host: &str) -> Answer {
    let body = json!({ "host": host, "environment": "production" });
    browser
        .post(&format!("/projects/{project}/websites"), body)
        .await
}

async fn add_key(browser: &mut Browser, project: &str, more: Value) -> Answer {
    let mut body = json!({ "name": "Server", "kind": "secret", "environment": "production", "drafts": false, "lifetime": "180_days" });
    for (name, value) in more.as_object().unwrap() {
        body[name] = value.clone();
    }
    browser
        .post(&format!("/projects/{project}/keys"), body)
        .await
}

async fn read_with(browser: &mut Browser, key: &str) -> Answer {
    let request = Request::get("/delivery/v1/key")
        .header(header::HOST, "cms.example.com")
        .header(header::AUTHORIZATION, format!("Bearer {key}"));
    browser.send(request.body(Body::empty()).unwrap()).await
}

/// All five together. What is not given uses the value of the server.
async fn set_limits(owner: &mut Browser, project: &str, some: Value) -> Answer {
    let mut body = json!({ "websites": null, "keys": null, "storage_gb": null, "per_minute": null, "jobs": null });
    for (name, value) in some.as_object().unwrap() {
        body[name] = value.clone();
    }
    let path = format!("/installation/projects/{project}/limits");
    owner.write("PATCH", &path, body).await
}

async fn usage(browser: &mut Browser, project: &str) -> Value {
    let answer = browser.get(&format!("/projects/{project}/usage")).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    answer.body
}

fn message(answer: &Answer) -> &str {
    answer.body["error"]["message"].as_str().unwrap()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_full_project_takes_nothing_new() {
    let (test, mut owner, project) =
        with(&[("PROJECT_MAX_WEBSITES", "1"), ("PROJECT_MAX_KEYS", "2")]).await;
    let first = add_website(&mut owner, &project, "a.example.com").await;
    assert_eq!(first.status, 201);
    let refused = add_website(&mut owner, &project, "b.example.com").await;
    expect(&refused, 409, "limit_reached");
    assert_eq!(
        message(&refused),
        "This project has 1 of 1 websites, so this one was not added. All others keep working. Remove one first, or ask the person who runs this server for more."
    );
    // Another project has its own count.
    let other = owner.project("Other").await;
    let there = add_website(&mut owner, &other, "b.example.com").await;
    assert_eq!(there.status, 201);

    let id = first.body["id"].as_str().unwrap();
    let path = format!("/projects/{project}/websites/{id}");
    assert_eq!(owner.write("DELETE", &path, json!({})).await.status, 204);
    let answer = add_website(&mut owner, &project, "b.example.com").await;
    assert_eq!(answer.status, 201, "one was removed");

    let key = add_key(&mut owner, &project, json!({})).await;
    assert_eq!(key.status, 201);
    assert_eq!(add_key(&mut owner, &project, json!({})).await.status, 201);
    let refused = add_key(&mut owner, &project, json!({})).await;
    expect(&refused, 409, "limit_reached");
    assert!(message(&refused).starts_with("This project has 2 of 2 working API keys"));
    // A key that should go can still be replaced. For a while, both work.
    let path = format!(
        "/projects/{project}/keys/{}",
        key.body["id"].as_str().unwrap()
    );
    let body = json!({ "old_key_works": "1_day" });
    let answer = owner.post(&format!("{path}/replace"), body).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    assert_eq!(
        usage(&mut owner, &project).await["keys"],
        json!({ "used": 3, "most": 2 })
    );
    // Neither a revoked key nor one whose time is over counts.
    let revoked = owner.post(&format!("{path}/revoke"), json!({})).await;
    assert_eq!(revoked.status, 204);
    test.as_owner("update api_keys set ends_at = now() - interval '1 second' where id = (select max(id::text)::uuid from api_keys)")
        .await;
    assert_eq!(usage(&mut owner, &project).await["keys"]["used"], 1);
    assert_eq!(add_key(&mut owner, &project, json!({})).await.status, 201);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn parallel_requests_stay_within_the_limits_of_a_project() {
    let (_test, owner, project) =
        with(&[("PROJECT_MAX_WEBSITES", "3"), ("PROJECT_MAX_KEYS", "3")]).await;
    let sites = (0..8).map(|number| {
        let (mut owner, project) = (owner.clone(), project.clone());
        tokio::spawn(async move {
            let host = format!("w{number}.example.com");
            add_website(&mut owner, &project, &host).await
        })
    });
    let keys = (0..8).map(|_| {
        let (mut owner, project) = (owner.clone(), project.clone());
        tokio::spawn(async move { add_key(&mut owner, &project, json!({})).await })
    });
    let (sites, keys): (Vec<_>, Vec<_>) = sites.zip(keys).unzip();
    for all in [sites, keys] {
        let mut added = 0;
        for one in all {
            let answer = one.await.unwrap();
            if answer.status == 201 {
                added += 1;
            } else {
                expect(&answer, 409, "limit_reached");
            }
        }
        assert_eq!(added, 3);
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn whoever_counts_has_the_project_alone() {
    let (test, owner, project, _shelf) = with_storage("1").await;
    let website = json!({ "host": "a.example.com", "environment": "production" });
    let key = json!({ "name": "Server", "kind": "secret", "environment": "production", "drafts": false, "lifetime": "180_days" });
    let file = json!({ "name": "a.mp4", "bytes": 5 });
    for (path, body) in [("websites", website), ("keys", key), ("media", file)] {
        // Another request that changes something here at the same moment.
        let mut other = test.database.begin().await.unwrap();
        sqlx::query("select from projects for share")
            .execute(&mut *other)
            .await
            .unwrap();
        let mut owner = owner.clone();
        let path = format!("/projects/{project}/{path}");
        let asked = tokio::spawn(async move { owner.post(&path, body).await });
        assert!(test.until_blocked().await, "it counts without waiting");
        other.commit().await.unwrap();
        assert_eq!(asked.await.unwrap().status, 201);
    }
}

async fn with_storage(limit: &str) -> (Test, Browser, String, Shelf) {
    let (shelf, url) = Shelf::start().await;
    let (test, owner, project) = with(&[
        ("STORAGE_URL", &url),
        ("STORAGE_KEY_ID", "marked-id"),
        ("STORAGE_SECRET_KEY", "marked-storage-secret"),
        ("MEDIA_URL", "https://media.example.com/files"),
        ("MEDIA_MAX_MB", "400"),
        ("PROJECT_MAX_STORAGE_GB", limit),
    ])
    .await;
    (test, owner, project, shelf)
}

const MB: i64 = 1024 * 1024;

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn parallel_uploads_stay_within_the_limit() {
    let (test, mut owner, project, _shelf) = with_storage("1").await;
    let path = format!("/projects/{project}/media");
    // Nothing is sent. The announced size counts from the start.
    let uploads = (0..8).map(|_| {
        let (mut owner, path) = (owner.clone(), path.clone());
        tokio::spawn(async move {
            let body = json!({ "name": "a.mp4", "bytes": 300 * MB });
            owner.post(&path, body).await
        })
    });
    let mut started = 0;
    for upload in uploads.collect::<Vec<_>>() {
        let answer = upload.await.unwrap();
        if answer.status == 201 {
            started += 1;
            continue;
        }
        expect(&answer, 409, "limit_reached");
        assert!(answer.body["url"].is_null());
        assert_eq!(
            message(&answer),
            "This project uses 900 MB of 1 GB, so this file does not fit. All others stay. Delete some first, or ask the person who runs this server for more."
        );
    }
    assert_eq!(started, 3);
    assert_eq!(
        usage(&mut owner, &project).await["storage"],
        json!({ "used": 900 * MB, "most": 1024 * MB })
    );
    // Exactly what is left still fits.
    let exact = json!({ "name": "a.mp4", "bytes": 124 * MB });
    assert_eq!(owner.post(&path, exact).await.status, 201);
    let one = json!({ "name": "a.mp4", "bytes": 1 });
    expect(&owner.post(&path, one).await, 409, "limit_reached");

    // An upload that nobody finished is forgotten after a day, and its place is free again.
    test.as_owner("update outbox_jobs set run_at = now() where kind = 'tidy_upload'")
        .await;
    test.send_mail().await;
    assert_eq!(usage(&mut owner, &project).await["storage"]["used"], 0);
}

fn photo(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x * y % 251) as u8, (x % 256) as u8, (y % 256) as u8])
    })
    .write_to(&mut bytes, image::ImageFormat::Jpeg)
    .unwrap();
    bytes.into_inner()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn storage_counts_the_smaller_copies_too() {
    let (test, mut owner, project, shelf) = with_storage("").await;
    let path = format!("/projects/{project}/media");
    let bytes = photo(1400, 900);
    let body = json!({ "name": "a.jpg", "bytes": bytes.len() });
    let started = owner.post(&path, body).await;
    assert_eq!(started.status, 201, "{started:?}");
    let url = url::Url::parse(started.body["url"].as_str().unwrap()).unwrap();
    shelf.put(url.path(), &bytes);
    let id = started.body["id"].as_str().unwrap();
    let sent = owner
        .post(&format!("{path}/{id}/uploaded"), json!({}))
        .await;
    assert_eq!(sent.status, 200, "{sent:?}");
    test.send_mail().await;

    let files = shelf.paths("rushwork-private");
    assert_eq!(files.len(), 4, "{files:?}");
    let stored: usize = files
        .iter()
        .map(|file| shelf.get(file).unwrap().0.len())
        .sum();
    assert_eq!(
        usage(&mut owner, &project).await["storage"],
        json!({ "used": stored, "most": null })
    );
    let gone = owner
        .write("DELETE", &format!("{path}/{id}"), json!({}))
        .await;
    assert_eq!(gone.status, 204, "{gone:?}");
    // It is still there for 30 days, so it still counts.
    let used = usage(&mut owner, &project).await["storage"]["used"].clone();
    assert_eq!(used, stored);
    let erased = owner.post(&format!("{path}/{id}/erase"), json!({})).await;
    assert_eq!(erased.status, 204, "{erased:?}");
    assert_eq!(usage(&mut owner, &project).await["storage"]["used"], 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_smaller_copies_stay_within_the_limit_too() {
    let (test, mut owner, project, shelf) = with_storage("1").await;
    let path = format!("/projects/{project}/media");
    let bytes = photo(1400, 900);
    let mut ids = Vec::new();
    for _ in 0..4 {
        let body = json!({ "name": "a.jpg", "bytes": bytes.len() });
        let started = owner.post(&path, body).await;
        let url = url::Url::parse(started.body["url"].as_str().unwrap()).unwrap();
        shelf.put(url.path(), &bytes);
        ids.push(started.body["id"].as_str().unwrap().to_owned());
    }
    // What is left takes every picture as it was sent, and the copies of only some.
    let used = i64::try_from(4 * bytes.len()).unwrap();
    let spare = i64::try_from(bytes.len()).unwrap() * 2;
    let rest = 1024 * MB - used - spare;
    let mut left = rest;
    while left > 0 {
        let part = left.min(400 * MB);
        let body = json!({ "name": "a.mp4", "bytes": part });
        assert_eq!(owner.post(&path, body).await.status, 201);
        left -= part;
    }
    for id in &ids {
        let sent = owner
            .post(&format!("{path}/{id}/uploaded"), json!({}))
            .await;
        assert_eq!(sent.status, 200, "{sent:?}");
    }
    // Two workers, as on a large installation.
    tokio::join!(test.send_mail(), test.send_mail());
    let mut states = Vec::new();
    for id in &ids {
        let file = owner.get(&format!("{path}/{id}")).await.body;
        states.push((file["state"].clone(), file["problem"].clone()));
    }
    let full = (json!("refused"), json!("storage_full"));
    assert!(states.contains(&full), "{states:?}");
    assert!(
        states.iter().any(|(state, _)| state == "ready"),
        "{states:?}"
    );
    let storage = usage(&mut owner, &project).await["storage"].clone();
    assert!(
        storage["used"].as_i64() <= storage["most"].as_i64(),
        "{storage}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn over_the_limit_stops_nothing_old() {
    let (test, mut owner, project) = with(&[]).await;
    let mut ids = Vec::new();
    for host in ["a.example.com", "b.example.com", "c.example.com"] {
        let answer = add_website(&mut owner, &project, host).await;
        ids.push(answer.body["id"].as_str().unwrap().to_owned());
    }
    let mut keys = Vec::new();
    for _ in 0..3 {
        keys.push(add_key(&mut owner, &project, json!({})).await.body);
    }
    let answer = set_limits(
        &mut owner,
        &project,
        json!({ "websites": 1, "keys": 1, "per_minute": 100 }),
    )
    .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(
        answer.body["usage"]["websites"],
        json!({ "used": 3, "most": 1 })
    );

    // All of them stay and can be changed.
    let base = format!("/projects/{project}");
    let list = owner.get(&format!("{base}/websites")).await;
    assert_eq!(list.body["websites"].as_array().unwrap().len(), 3);
    let path = format!("{base}/websites/{}", ids[2]);
    let answer = owner.write("PATCH", &path, json!({ "name": "Shop" })).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let answer = owner.post(&format!("{path}/check"), json!({})).await;
    assert!(answer.status.is_success(), "{answer:?}");
    for key in &keys {
        // Each may still ask 600 times. Together they get 100.
        let text = key["key"].as_str().unwrap();
        assert_eq!(read_with(&mut test.browser(), text).await.status, 200);
        assert_eq!(key["per_minute"], 600);
    }
    // Only new things are refused.
    let answer = add_website(&mut owner, &project, "d.example.com").await;
    expect(&answer, 409, "limit_reached");
    assert!(message(&answer).starts_with("This project has 3 of 1 websites"));
    expect(
        &add_key(&mut owner, &project, json!({ "per_minute": 10 })).await,
        409,
        "limit_reached",
    );

    // A new number for a key follows the limit of the project.
    let path = format!("{base}/keys/{}", keys[0]["id"].as_str().unwrap());
    // What it already has can stay.
    let to = |number: i32| json!({ "per_minute": number, "networks": [] });
    for (number, status) in [(601, 422), (600, 200), (100, 200), (101, 422)] {
        let answer = owner.write("PATCH", &path, to(number)).await;
        assert_eq!(answer.status, status, "{number}: {answer:?}");
        if status == 422 {
            let fields = json!({ "per_minute": "out_of_range" });
            assert_eq!(answer.body["error"]["fields"], fields);
        }
    }
    set_limits(&mut owner, &project, json!({ "per_minute": 20_000 })).await;
    assert_eq!(owner.write("PATCH", &path, to(20_000)).await.status, 200);
    // Nobody chose a number here, and 600 would be more than the project may send.
    set_limits(&mut owner, &project, json!({ "per_minute": 50 })).await;
    let answer = add_key(&mut owner, &project, json!({})).await;
    assert_eq!(
        (answer.status.as_u16(), &answer.body["per_minute"]),
        (201, &json!(50)),
        "{answer:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn all_keys_of_a_project_count_together() {
    let (test, mut owner, project) = with(&[]).await;
    let other = owner.project("Other").await;
    let mut keys = Vec::new();
    for project in [&project, &project, &other] {
        let key = add_key(&mut owner, project, json!({})).await;
        keys.push(key.body["key"].as_str().unwrap().to_owned());
    }
    let pass = json!({ "environment": "production" });
    let path = format!("/projects/{project}/explorer/pass");
    let pass = owner.post(&path, pass).await;
    let pass = pass.body["pass"].as_str().unwrap().to_owned();
    set_limits(&mut owner, &project, json!({ "per_minute": 5 })).await;

    for key in [&keys[0], &keys[1], &pass, &keys[0], &keys[1]] {
        let answer = read_with(&mut owner, key).await;
        assert_eq!(answer.status, 200, "{answer:?}");
    }
    for key in [&keys[0], &keys[1], &pass] {
        let answer = read_with(&mut owner, key).await;
        expect(&answer, 429, "too_many");
        let wait = answer.body["error"]["retry_after_seconds"].as_u64();
        assert!((1..=60).contains(&wait.unwrap()), "{answer:?}");
        assert_eq!(
            answer.headers["retry-after"],
            wait.unwrap().to_string().as_str()
        );
    }
    assert_eq!(read_with(&mut owner, &keys[2]).await.status, 200);

    // A read stays a read. The numbers are saved later, and only what was answered counts.
    let rows = "select count(*) from project_usage";
    assert_eq!(test.really(rows).await, 0);
    test.app.requests.save(&test.database).await.unwrap();
    assert_eq!(test.really(rows).await, 2);
    let expected = json!({ "busiest_minute": 5, "last_30_days": 5, "most": 5 });
    assert_eq!(usage(&mut owner, &project).await["requests"], expected);
    // Saving again adds nothing, and another server adds to the same row.
    test.app.requests.save(&test.database).await.unwrap();
    let second = test.restarted(&[]).await;
    let mut browser = Test::browser_for(second.clone());
    for _ in 0..3 {
        assert_eq!(read_with(&mut browser, &keys[0]).await.status, 200);
    }
    second.requests.save(&test.database).await.unwrap();
    let expected = json!({ "busiest_minute": 5, "last_30_days": 8, "most": 5 });
    assert_eq!(usage(&mut owner, &project).await["requests"], expected);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn requests_that_cannot_be_saved_wait() {
    let (test, mut owner, project) = with(&[]).await;
    let key = add_key(&mut owner, &project, json!({})).await;
    let key = key.body["key"].as_str().unwrap();
    assert_eq!(read_with(&mut owner, key).await.status, 200);
    test.as_owner("alter table project_usage rename to elsewhere")
        .await;
    assert!(test.app.requests.save(&test.database).await.is_err());
    test.as_owner("alter table elsewhere rename to project_usage")
        .await;
    assert_eq!(read_with(&mut owner, key).await.status, 200);
    test.app.requests.save(&test.database).await.unwrap();
    assert_eq!(
        usage(&mut owner, &project).await["requests"],
        json!({ "busiest_minute": 2, "last_30_days": 2, "most": 6000 })
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn days_are_forgotten_after_a_month() {
    let (test, mut owner, project) = with(&[]).await;
    test.as_owner(
        "insert into project_usage (project_id, day, requests, busiest_minute)
         select p.id, (now() at time zone 'utc')::date - days, 10, 100 + days from projects p, unnest(array[0, 29, 30, 200]) days",
    )
    .await;
    // The page never shows an older day, even before it is erased.
    let expected = json!({ "busiest_minute": 129, "last_30_days": 20, "most": 6000 });
    assert_eq!(usage(&mut owner, &project).await["requests"], expected);
    rushwork::workers::clean(&test.database).await.unwrap();
    assert_eq!(test.really("select count(*) from project_usage").await, 2);
    assert_eq!(usage(&mut owner, &project).await["requests"], expected);
}

/// Jobs that find nothing to do, so only their order counts.
async fn add_jobs(test: &Test, project: Uuid, lane: &str, count: i32) {
    let jobs = sqlx::query(
        "insert into outbox_jobs (id, kind, payload, mail, lane)
         select gen_random_uuid(), 'check_answer', jsonb_build_object('project', $1::uuid, 'website', gen_random_uuid()), false, $2
         from generate_series(1, $3)",
    );
    jobs.bind(project)
        .bind(lane)
        .bind(count)
        .execute(&test.database)
        .await
        .unwrap();
}

async fn id_of(test: &Test, slug: &str) -> Uuid {
    sqlx::query_scalar("select id from projects where slug = $1")
        .bind(slug)
        .fetch_one(&test.database)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn one_project_cannot_fill_the_worker() {
    let (test, mut owner, busy) = with(&[]).await;
    let calm = owner.project("Calm").await;
    let (busy_id, calm_id) = (id_of(&test, &busy).await, id_of(&test, &calm).await);
    let left = async |project: Uuid| -> i64 {
        sqlx::query_scalar("select count(*) from outbox_jobs where project_id = $1")
            .bind(project)
            .fetch_one(&test.database)
            .await
            .unwrap()
    };
    test.send_mail().await;
    // Each lane by itself: a thousand jobs came first, and the one of the other project waits for one of them at most.
    for lane in ["main", "webhooks", "slow", "releases"] {
        add_jobs(&test, busy_id, lane, 1000).await;
        add_jobs(&test, calm_id, lane, 1).await;
        test.worker.work_once().await.unwrap();
        test.worker.work_once().await.unwrap();
        assert_eq!(left(calm_id).await, 0, "{lane}");
        assert_eq!(left(busy_id).await, 999, "{lane}");
        // The emails of accounts take turns like a project.
        let mut db = test.database.acquire().await.unwrap();
        outbox::add(&mut db, outbox::Mail::Nothing).await.unwrap();
        drop(db);
        test.worker.work_once().await.unwrap();
        test.worker.work_once().await.unwrap();
        let mail = "select count(*) from outbox_jobs where mail and done_at is null";
        assert_eq!(test.count(mail).await, 0, "{lane}");
        test.as_owner("delete from outbox_jobs").await;
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_project_gets_its_share_of_the_worker() {
    let (test, mut owner, busy) = with(&[]).await;
    let calm = owner.project("Calm").await;
    let (busy_id, calm_id) = (id_of(&test, &busy).await, id_of(&test, &calm).await);
    test.send_mail().await;
    add_jobs(&test, busy_id, "webhooks", 40).await;
    let take = async |lane: Lane| {
        let database = &test.database;
        let job = outbox::take(database, lane, Uuid::nil(), 4).await;
        job.unwrap()
    };
    // Many workers at the same moment, and none of them sees a free place that another one takes.
    let takers = (0..10).map(|_| {
        let database = test.database.clone();
        tokio::spawn(async move {
            let job = outbox::take(&database, Lane::Webhooks, Uuid::nil(), 4).await;
            job.unwrap()
        })
    });
    let mut jobs = Vec::new();
    for taker in takers.collect::<Vec<_>>() {
        jobs.extend(taker.await.unwrap());
    }
    assert_eq!(jobs.len(), 4);
    assert_eq!(
        usage(&mut owner, &busy).await["jobs"],
        json!({ "used": 4, "most": 4 })
    );

    // Its other lanes are full too, but its emails are not. Other projects go on.
    add_jobs(&test, busy_id, "slow", 1).await;
    assert!(take(Lane::Slow).await.is_none());
    add_jobs(&test, calm_id, "slow", 1).await;
    assert!(take(Lane::Slow).await.is_some());
    add_jobs(&test, calm_id, "webhooks", 1).await;
    assert!(take(Lane::Webhooks).await.is_some());
    add_jobs(&test, busy_id, "main", 1).await;
    assert!(take(Lane::Main).await.is_some());

    // Nothing is lost: a finished job makes room for the next one.
    outbox::finish(&test.database, &jobs[0]).await.unwrap();
    assert!(take(Lane::Slow).await.is_some(), "the file that waited");
    assert!(take(Lane::Webhooks).await.is_none());

    // Its own limit counts instead of the one of the server, in both directions.
    let answer = set_limits(&mut owner, &busy, json!({ "jobs": 5 })).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert!(take(Lane::Webhooks).await.is_some());
    assert!(take(Lane::Webhooks).await.is_none());
    set_limits(&mut owner, &busy, json!({ "jobs": 1 })).await;
    outbox::finish(&test.database, &jobs[1]).await.unwrap();
    assert!(take(Lane::Webhooks).await.is_none());
    // A worker that vanished holds no place forever.
    test.as_owner("update outbox_jobs set leased_until = now() - interval '1 second' where leased_until is not null")
        .await;
    assert!(take(Lane::Webhooks).await.is_some());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn only_the_server_owner_sets_limits() {
    let (test, mut owner, project) = with(&[]).await;
    let path = format!("/installation/projects/{project}/limits");
    let mut person = test.member("person@example.com").await;
    person.add_phone().await;
    let own = person.project("Own").await;
    // Even the owner of a project only sees the numbers.
    for project in [&project, &own] {
        let path = format!("/installation/projects/{project}/limits");
        expect(&person.get(&path).await, 404, "not_found");
        let answer = set_limits(&mut person, project, json!({ "websites": 400 })).await;
        expect(&answer, 404, "not_found");
    }
    assert_eq!(usage(&mut person, &own).await["websites"]["most"], 20);
    expect(
        &person.get(&format!("/projects/{project}/usage")).await,
        404,
        "not_found",
    );
    let unknown = set_limits(&mut owner, "no-such-project-abcd", json!({})).await;
    expect(&unknown, 404, "not_found");

    let answer = owner.get(&path).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    let nothing = json!({ "websites": null, "keys": null, "storage_gb": null, "per_minute": null, "jobs": null });
    assert_eq!(answer.body["own"], nothing);
    assert_eq!(
        answer.body["server"],
        json!({ "websites": 20, "keys": 50, "storage_gb": null, "per_minute": 6000, "jobs": 4 })
    );
    assert_eq!(answer.body["name"], "Example site");

    // A number left out is a mistake, not a wish for the value of the server.
    let answer = owner.write("PATCH", &path, json!({ "websites": 5 })).await;
    expect(&answer, 422, "invalid_fields");
    let wrong = json!({ "websites": 0, "keys": 501, "storage_gb": -1, "per_minute": 1_000_001, "jobs": 101 });
    let answer = set_limits(&mut owner, &project, wrong).await;
    expect(&answer, 422, "invalid_fields");
    let fields = answer.body["error"]["fields"].as_object().unwrap();
    assert_eq!(fields.len(), 5);
    assert!(fields.values().all(|word| word == "out_of_range"));
    assert_eq!(owner.get(&path).await.body["own"], nothing);

    let new = json!({ "websites": 30, "keys": 5, "storage_gb": 10, "per_minute": 900, "jobs": 2 });
    test.as_owner("update sessions set checked_at = now() - interval '11 minutes'")
        .await;
    let answer = set_limits(&mut owner, &project, new.clone()).await;
    expect(&answer, 403, "step_up_required");
    assert_eq!(owner.get(&path).await.body["own"], nothing);
    test.as_owner("update sessions set checked_at = now()")
        .await;
    let answer = set_limits(&mut owner, &project, new.clone()).await;
    assert_eq!((answer.status.as_u16(), &answer.body["own"]), (200, &new));
    let all = usage(&mut owner, &project).await;
    assert_eq!(all["storage"]["most"], 10 * 1024 * MB);
    assert_eq!(all["requests"]["most"], 900);
    assert_eq!(all["jobs"]["most"], 2);
    // The other project keeps the values of the server.
    assert_eq!(usage(&mut person, &own).await["keys"]["most"], 50);

    // The project hears of it, without the numbers. Saving the same again is no news.
    set_limits(&mut owner, &project, new).await;
    let events = "select count(*) from audit_events e join projects p on p.id = e.target_id where e.action = 'project.limits_changed' and e.target_type = 'project'";
    assert_eq!(test.really(events).await, 1);
    let log = owner.get(&format!("/projects/{project}/activity")).await;
    assert_eq!(log.body["events"][0]["action"], "project.limits_changed");

    // Back to the values of the server.
    let answer = set_limits(&mut owner, &project, json!({})).await;
    assert_eq!(answer.body["own"], nothing);
    assert_eq!(usage(&mut owner, &project).await["websites"]["most"], 20);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_role_for_websites_reads_one_number_only() {
    let (test, mut owner, project) = with(&[]).await;
    set_limits(&mut owner, &project, json!({ "per_minute": 70 })).await;
    let project = id_of(&test, &project).await;
    let mut db = test.app.delivery.begin().await.unwrap();
    let none: Vec<i32> = sqlx::query_scalar("select per_minute from project_limits")
        .fetch_all(&mut *db)
        .await
        .unwrap();
    assert!(none.is_empty(), "no project is open");
    sqlx::query("select set_config('rushwork.project', $1, true)")
        .bind(project.to_string())
        .execute(&mut *db)
        .await
        .unwrap();
    let own: Vec<i32> = sqlx::query_scalar("select per_minute from project_limits")
        .fetch_all(&mut *db)
        .await
        .unwrap();
    assert_eq!(own, [70]);
    drop(db);
    for sql in [
        "select websites from project_limits",
        "update project_limits set per_minute = 1",
        "select day from project_usage",
        "select id from outbox_jobs",
    ] {
        let refused = sqlx::query(sql).execute(&test.app.delivery).await;
        let error = refused.unwrap_err();
        let code = error.as_database_error().unwrap().code().unwrap();
        assert_eq!(code, "42501", "{sql}");
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_update_keeps_files_and_waiting_work() {
    use sqlx::{Connection, Row};
    let (name, owner_url) = Test::before(17).await;
    let mut owner = sqlx::PgConnection::connect(&owner_url).await.unwrap();
    // A picture with copies, a video, and work of every kind that was waiting.
    let old = "
        alter table media no force row level security;
        insert into projects (id, slug, name) values ('00000000-0000-0000-0000-000000000001', 'old', 'Old');
        insert into media (project_id, id, name, file_name, folder, state, bytes, kind, content_type, extension, width, height, sizes) values
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'a', 'a', repeat('a', 32), 'ready', 1000, 'image', 'image/jpeg', 'jpg', 1000, 500, '{100,500}'),
            ('00000000-0000-0000-0000-000000000001', gen_random_uuid(), 'b', 'b', repeat('b', 32), 'ready', 5000, 'video', 'video/mp4', 'mp4', null, null, '{}');
        alter table media force row level security;
        insert into outbox_jobs (id, kind, payload, mail, lane, done_at) values
            (gen_random_uuid(), 'erase_files', '{\"files\": [\"00000000-0000-0000-0000-000000000001/aaaa/a.jpg\"]}', false, 'slow', null),
            (gen_random_uuid(), 'check_website', '{\"project\": \"00000000-0000-0000-0000-000000000001\", \"website\": \"00000000-0000-0000-0000-000000000002\"}', false, 'slow', null),
            (gen_random_uuid(), 'nothing', '{}', true, 'main', null),
            (gen_random_uuid(), 'erase_files', '{}', false, 'slow', now());";
    sqlx::raw_sql(old).execute(&mut owner).await.unwrap();
    rushwork::database::migrate(&owner_url.clone().into())
        .await
        .unwrap();

    let test = Test::on(name, owner_url, &[]).await;
    // A tenth and a half of the width are a hundredth and a quarter of the pixels.
    let sizes = test
        .as_owner("select copy_bytes from media order by name")
        .await;
    let sizes: Vec<i64> = sizes.iter().map(|row| row.get(0)).collect();
    assert_eq!(sizes, [260, 0]);
    let jobs = test
        .as_owner("select kind, project_id is not null, done_at is null from outbox_jobs order by 1, 3 desc")
        .await;
    let jobs: Vec<(String, bool, bool)> = jobs
        .iter()
        .map(|row| (row.get(0), row.get(1), row.get(2)))
        .collect();
    let job = |kind: &str, project, waits| (kind.to_owned(), project, waits);
    assert_eq!(
        jobs,
        [
            job("check_website", true, true),
            job("erase_files", true, true),
            job("erase_files", false, false),
            job("nothing", false, true),
        ]
    );
    let taken = outbox::take(&test.database, Lane::Slow, Uuid::nil(), 4).await;
    assert!(taken.unwrap().unwrap().task().is_some());
    let open = "select count(*) from pg_class where relnamespace = 'public'::regnamespace and relrowsecurity and not relforcerowsecurity";
    assert_eq!(test.really(open).await, 0);
}
