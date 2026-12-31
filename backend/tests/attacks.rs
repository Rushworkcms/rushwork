//! One test for each attack in the threat list. Run with: cargo test --test attacks -- --ignored

mod common;

use std::time::Instant;

use axum::{
    body::Body,
    http::{StatusCode, header},
};
use common::{Browser, OTHER_PASSWORD, PASSWORD, SITE, Test, all_routes, env, token_in, wait};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection, Row};
use uuid::Uuid;

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn answers_match_for_known_and_unknown_email() {
    let (test, _) = Test::with_owner().await;
    test.member("you@example.com").await;
    let mut browser = test.browser();
    let same = |a: common::Answer, b: common::Answer| {
        let clean = |mut answer: common::Answer| {
            if let Some(error) = answer.body.get_mut("error") {
                error["request_id"] = Value::Null;
            }
            let names: Vec<String> = answer.headers.keys().map(ToString::to_string).collect();
            (answer.status, answer.body, names)
        };
        assert_eq!(clean(a), clean(b));
    };

    let jobs = "select count(*) from outbox_jobs";
    let known = browser.sign_in("you@example.com", OTHER_PASSWORD).await;
    same(
        known,
        browser.sign_in("nobody@example.com", OTHER_PASSWORD).await,
    );
    for path in ["/auth/password/forgot", "/auth/email/resend-verification"] {
        let before = test.count(jobs).await;
        let known = browser
            .post(path, json!({ "email": "you@example.com" }))
            .await;
        let middle = test.count(jobs).await;
        same(
            known,
            browser
                .post(path, json!({ "email": "nobody@example.com" }))
                .await,
        );
        assert_eq!(
            (middle - before, test.count(jobs).await - middle),
            (1, 1),
            "the same work is saved"
        );
    }
    let register =
        |email: &str| json!({ "name": "Your Name", "email": email, "password": PASSWORD });
    let known = browser
        .post("/auth/register", register("you@example.com"))
        .await;
    same(
        known,
        browser
            .post("/auth/register", register("nobody@example.com"))
            .await,
    );
    test.send_mail().await;
    let letters = test.letters();
    assert!(
        letters
            .iter()
            .any(|letter| letter.contains("To: you@example.com")
                && letter.contains("You already have an account"))
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn timing_matches_within_noise() {
    let (test, _) = Test::with_owner().await;
    for index in 0..40 {
        // A stored password opens only for its own account, so a copied one would take the path of an unknown address.
        let user = Uuid::now_v7();
        let stored = test
            .app
            .hasher
            .hash(PASSWORD.to_owned().into(), user)
            .await
            .unwrap();
        sqlx::query(
            "insert into users (id, email, email_normalized, name) values ($1, $2, $2, 'x')",
        )
        .bind(user)
        .bind(format!("known{index}@example.com"))
        .execute(&test.database)
        .await
        .unwrap();
        sqlx::query(
            "insert into password_credentials (user_id, encrypted_hash, key_id) values ($1, $2, $3)",
        )
        .bind(user)
        .bind(stored.encrypted_hash)
        .bind(stored.key_id)
        .execute(&test.database)
        .await
        .unwrap();
    }

    let mut times = [Vec::new(), Vec::new()];
    for index in 0..40 {
        for (kind, name) in ["known", "nobody"].into_iter().enumerate() {
            let mut browser = test.browser();
            let token = browser.csrf().await;
            let started = Instant::now();
            let answer = login_with(
                &mut browser,
                &token,
                &format!("{name}{index}@example.com"),
                OTHER_PASSWORD,
            )
            .await;
            times[kind].push(started.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(answer.status, 401);
        }
    }
    let mut browser = test.browser();
    let token = browser.csrf().await;
    let right = login_with(&mut browser, &token, "known0@example.com", PASSWORD).await;
    assert_eq!(right.status, 200, "the known accounts have real passwords");

    // Other programs only ever add time, so the fastest try of each kind shows the real work.
    let [known, unknown] = times.map(|times| times.into_iter().fold(f64::INFINITY, f64::min));
    let difference = (known - unknown).abs() / known.max(unknown);
    assert!(
        difference < 0.2,
        "known {known:.1} ms, unknown {unknown:.1} ms"
    );
}

async fn login_with(
    browser: &mut Browser,
    token: &str,
    email: &str,
    password: &str,
) -> common::Answer {
    let request = browser
        .request("POST", "/auth/login")
        .header(header::ORIGIN, SITE)
        .header("x-csrf-token", token)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "email": email, "password": password }).to_string(),
        ))
        .unwrap();
    browser.send(request).await
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_hundred_parallel_guesses_all_count() {
    let (test, _) = Test::with_owner().await;
    test.member("you@example.com").await;
    let guesses = (0..200).map(|index| {
        let mut browser = test.browser();
        tokio::spawn(async move {
            browser
                .sign_in("you@example.com", &format!("wrong guess number {index}"))
                .await
                .status
        })
    });
    for guess in guesses.collect::<Vec<_>>() {
        let status = guess.await.unwrap();
        assert!(
            [StatusCode::UNAUTHORIZED, StatusCode::SERVICE_UNAVAILABLE].contains(&status),
            "{status}"
        );
    }
    let row = sqlx::query("select count, paused_until > now() as paused from sign_in_failures")
        .fetch_one(&test.database)
        .await
        .unwrap();
    assert_eq!(
        (row.get::<i32, _>("count"), row.get::<bool, _>("paused")),
        (5, true),
        "5 guesses, then a pause"
    );
    let answer = test.browser().sign_in("you@example.com", PASSWORD).await;
    assert_eq!(
        answer.code(),
        "sign_in_failed",
        "a pause refuses the right password too, in the same words"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn pauses_grow_and_after_fifty_only_a_reset_helps() {
    let (test, _) = Test::with_owner().await;
    test.member("you@example.com").await;
    let mut browser = test.browser();
    let mut pauses = Vec::new();
    for count in 1..=50 {
        assert_eq!(
            browser
                .sign_in("you@example.com", OTHER_PASSWORD)
                .await
                .status,
            401
        );
        // The network limit is not what this test is about.
        browser.address = format!("198.19.{}.1", count);
        let row = sqlx::query(
            "with old as (select paused_until - now() as pause from sign_in_failures),
                  done as (update sign_in_failures set paused_until = null returning count)
             select done.count, coalesce(round(extract(epoch from old.pause)), 0)::bigint as pause from old, done",
        )
        .fetch_one(&test.database)
        .await
        .unwrap();
        assert_eq!(row.get::<i32, _>("count"), count);
        pauses.push(row.get::<i64, _>("pause"));
    }
    assert_eq!(
        pauses[..13],
        [0, 0, 0, 0, 30, 60, 120, 240, 480, 960, 1920, 3600, 3600]
    );
    assert_eq!(
        test.browser()
            .sign_in("you@example.com", PASSWORD)
            .await
            .status,
        401,
        "locked for unknown devices"
    );

    let mut stranger = test.browser();
    stranger
        .post(
            "/auth/password/forgot",
            json!({ "email": "you@example.com" }),
        )
        .await;
    let token = test.token().await;
    stranger
        .post(
            "/auth/password/reset",
            json!({ "token": token, "password": OTHER_PASSWORD }),
        )
        .await;
    assert_eq!(
        test.browser()
            .sign_in("you@example.com", OTHER_PASSWORD)
            .await
            .status,
        200
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn known_device_signs_in_during_attack() {
    let (test, _) = Test::with_owner().await;
    let mut mine = test.member("you@example.com").await;
    mine.post("/auth/logout", Value::Null).await;
    let mut attacker = test.browser();
    for _ in 0..8 {
        attacker.sign_in("you@example.com", OTHER_PASSWORD).await;
    }
    assert_eq!(
        test.browser()
            .sign_in("you@example.com", PASSWORD)
            .await
            .status,
        401,
        "paused for others"
    );
    assert_eq!(mine.sign_in("you@example.com", PASSWORD).await.status, 200);
    assert_eq!(
        test.browser()
            .sign_in("you@example.com", PASSWORD)
            .await
            .status,
        401,
        "the attack stays blocked"
    );

    // A stolen device cookie gives 5 guesses, not endless ones.
    for _ in 0..5 {
        mine.sign_in("you@example.com", OTHER_PASSWORD).await;
    }
    assert_eq!(mine.sign_in("you@example.com", PASSWORD).await.status, 401);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn address_limit_holds_across_accounts() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.browser();
    let token = browser.csrf().await;
    let mut other = test.browser();
    for index in 0..30 {
        let answer = login_with(
            &mut browser,
            &token,
            &format!("a{index}@example.com"),
            OTHER_PASSWORD,
        )
        .await;
        assert_eq!(answer.status, 401, "{index}");
    }
    let answer = login_with(&mut browser, &token, "b@example.com", OTHER_PASSWORD).await;
    assert_eq!((answer.status.as_u16(), answer.code()), (429, "too_many"));
    let seconds = answer.body["error"]["retry_after_seconds"]
        .as_u64()
        .unwrap();
    assert!((1..=300).contains(&seconds));
    assert_eq!(answer.headers["retry-after"], seconds.to_string().as_str());
    assert_eq!(
        other.sign_in("b@example.com", OTHER_PASSWORD).await.status,
        401,
        "another network is not affected"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL and Redis"]
async fn address_limit_is_shared_and_survives_a_redis_failure() {
    let test = Test::with(&[("REDIS_URL", &env("REDIS_URL"))]).await;
    test.set_up().await;
    let key = format!("test-{}", uuid::Uuid::now_v7());
    let second = rushwork::App {
        limiter: std::sync::Arc::new(rushwork::middleware::limiter::Limiter::new(
            test.app.redis.clone(),
        )),
        ..test.app.clone()
    };
    let minute = rushwork::middleware::limiter::MINUTE;
    for app in [&test.app, &second, &test.app] {
        app.limit("shared", &key, 3, minute).await.unwrap();
    }
    assert!(
        second.limit("shared", &key, 3, minute).await.is_err(),
        "both processes count together"
    );

    let test = Test::with(&[("REDIS_URL", "redis://127.0.0.1:1")]).await;
    let mut browser = test.set_up().await;
    let started = Instant::now();
    assert_eq!(
        browser.sign_in("owner@example.com", PASSWORD).await.status,
        200
    );
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    for _ in 0..3 {
        test.app.limit("alone", &key, 3, minute).await.unwrap();
    }
    assert!(test.app.limit("alone", &key, 3, minute).await.is_err());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn attacker_password_never_activates() {
    let (test, _) = Test::with_owner().await;
    let mut attacker = test.browser();
    attacker.post("/auth/register", json!({ "name": "Attacker", "email": "victim@example.com", "password": OTHER_PASSWORD })).await;
    let first = test.token().await;
    let mut victim = test.browser();
    victim
        .post(
            "/auth/register",
            json!({ "name": "Victim", "email": "victim@example.com", "password": PASSWORD }),
        )
        .await;
    let second = test.token().await;
    let verify = |token: &str| json!({ "token": token, "password": PASSWORD });
    assert_eq!(
        victim
            .post("/auth/email/verify", verify(&first))
            .await
            .code(),
        "sign_in_failed",
        "the attacker's link"
    );
    assert_eq!(
        victim
            .post("/auth/email/verify", verify(&second))
            .await
            .status,
        204
    );
    assert_eq!(
        attacker
            .sign_in("victim@example.com", OTHER_PASSWORD)
            .await
            .status,
        401
    );
    let answer = attacker
        .post(
            "/auth/email/verify",
            json!({ "token": first, "password": OTHER_PASSWORD }),
        )
        .await;
    assert_eq!(
        answer.code(),
        "link_invalid",
        "every waiting registration for the address is gone"
    );
    assert_eq!(
        victim.sign_in("victim@example.com", PASSWORD).await.body["name"],
        "Victim"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_resets_at_once_one_wins() {
    let (test, _) = Test::with_owner().await;
    test.member("you@example.com").await;
    test.browser()
        .post(
            "/auth/password/forgot",
            json!({ "email": "you@example.com" }),
        )
        .await;
    let token = test.token().await;
    let tries = (0..6).map(|index| {
        let (mut browser, token) = (test.browser(), token.clone());
        tokio::spawn(async move {
            let password = format!("velvet anchor tumbles {index}");
            browser
                .post(
                    "/auth/password/reset",
                    json!({ "token": token, "password": password }),
                )
                .await
                .status
                .as_u16()
        })
    });
    let mut answers = Vec::new();
    for attempt in tries.collect::<Vec<_>>() {
        answers.push(attempt.await.unwrap());
    }
    answers.sort_unstable();
    assert_eq!(answers, [204, 410, 410, 410, 410, 410]);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn parallel_setup_one_wins() {
    let test = Test::new().await;
    let code = test.setup_code().await;
    let tries = (0..6).map(|index| {
        let (mut browser, code) = (test.browser(), code.clone());
        tokio::spawn(async move {
            let body = json!({ "setup_code": code, "name": "Owner", "email": format!("owner{index}@example.com"), "password": PASSWORD });
            browser.post("/setup", body).await.status.as_u16()
        })
    });
    let mut answers = Vec::new();
    for attempt in tries.collect::<Vec<_>>() {
        answers.push(attempt.await.unwrap());
    }
    answers.sort_unstable();
    assert_eq!(answers, [201, 404, 404, 404, 404, 404]);
    assert_eq!(test.count("select count(*) from users").await, 1);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn forged_host_header_changes_nothing() {
    let (test, _) = Test::with_owner().await;
    test.member("you@example.com").await;
    let mut browser = test.browser();
    let token = browser.csrf().await;
    let mut request = browser
        .request("POST", "/auth/password/forgot")
        .header(header::ORIGIN, SITE)
        .header("x-csrf-token", token)
        .header("x-forwarded-host", "evil.example.net")
        .header("x-forwarded-for", "1.1.1.1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "email": "you@example.com" }).to_string(),
        ))
        .unwrap();
    request
        .headers_mut()
        .insert(header::HOST, "evil.example.net".parse().unwrap());
    assert_eq!(browser.send(request).await.status, 202);
    let letter = test.letter().await;
    assert!(
        letter.contains("https://cms.example.com/reset-password#") && !letter.contains("evil"),
        "{letter}"
    );
    assert_eq!(
        test.count("select count(*) from audit_events where address = '1.1.1.1'")
            .await,
        0
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn session_value_changes_at_sign_in() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let planted = browser.cookies["__Host-cms_session"].clone();
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        200
    );
    assert_ne!(browser.cookies["__Host-cms_session"], planted);
    browser
        .cookies
        .insert("__Host-cms_session".into(), planted.clone());
    assert!(
        !browser.is_signed_in().await,
        "ended_session_fails_on_next_request"
    );
    let stored: Vec<u8> = sqlx::query_scalar("select token_hash from sessions limit 1")
        .fetch_one(&test.database)
        .await
        .unwrap();
    assert!(!planted.as_bytes().starts_with(&stored));
}

/// Every write of the admin API, from its own description.
fn writes() -> Vec<(String, String)> {
    all_routes()
        .into_iter()
        .filter(|(method, _)| method != "GET")
        .map(|(method, path)| (method, path.trim_start_matches("/api/v1").to_owned()))
        .collect()
}

/// The tests here learn the routes from the description, so none may be missing in it.
#[test]
fn every_route_is_described() {
    let source = include_str!("../src/routes/mod.rs");
    let (routes, description) = source.split_once("#[derive(OpenApi)]").unwrap();
    let mut handlers = 0;
    for call in ["get(", "post(", "patch(", "delete(", "put("] {
        for part in routes.split(call).skip(1) {
            let handler = part.split(')').next().unwrap().trim();
            if handler.contains("::") {
                handlers += 1;
                assert!(
                    description.contains(&format!("        {handler},\n")),
                    "{handler} is not described"
                );
            }
        }
    }
    assert_eq!(handlers, all_routes().len());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn missing_or_foreign_token_refused_on_every_write() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let mine = browser.csrf().await;
    let foreign = test.member("other@example.com").await.csrf().await;
    let visitor = test.browser().csrf().await;

    for (method, path) in &writes() {
        let cases: [(&str, Option<&str>, Option<&str>, &str); 7] = [
            ("no token", Some(SITE), None, "same-origin"),
            (
                "another person's token",
                Some(SITE),
                Some(&foreign),
                "same-origin",
            ),
            (
                "a visitor's token",
                Some(SITE),
                Some(&visitor),
                "same-origin",
            ),
            ("no origin", None, Some(&mine), "same-origin"),
            (
                "another origin",
                Some("https://evil.example.net"),
                Some(&mine),
                "cross-site",
            ),
            (
                "a lookalike origin",
                Some("https://cms.example.com.evil.net"),
                Some(&mine),
                "same-origin",
            ),
            ("a sibling site", Some(SITE), Some(&mine), "same-site"),
        ];
        for (what, origin, token, site) in cases {
            let mut request = browser
                .request(method, path)
                .header("sec-fetch-site", site)
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(origin) = origin {
                request = request.header(header::ORIGIN, origin);
            }
            if let Some(token) = token {
                request = request.header("x-csrf-token", token);
            }
            let answer = browser.send(request.body(Body::from("{}")).unwrap()).await;
            assert_eq!(
                (answer.status.as_u16(), answer.code()),
                (403, "csrf_failed"),
                "{method} {path} with {what}"
            );
        }
        // The guard lets the right token through. Whatever stops it now is something else.
        if path != "/auth/logout" {
            assert_ne!(
                browser.write(method, path, json!({})).await.code(),
                "csrf_failed",
                "{method} {path}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn sign_in_from_other_origin_refused() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.browser();
    let token = browser.csrf().await;
    // What a form on another site can send: no token, and not JSON.
    let request = browser
        .request("POST", "/auth/login")
        .header(header::ORIGIN, "https://evil.example.net")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("email=owner@example.com"))
        .unwrap();
    assert_eq!(browser.send(request).await.code(), "csrf_failed");
    // Even with a token, only JSON is read.
    let request = browser
        .request("POST", "/auth/login")
        .header(header::ORIGIN, SITE)
        .header("x-csrf-token", token)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(
            json!({ "email": "owner@example.com", "password": PASSWORD }).to_string(),
        ))
        .unwrap();
    assert_eq!(browser.send(request).await.code(), "not_json");
}

/// A body with every field of a schema, each filled with something of the right type.
fn example(schemas: &Value, schema: &Value) -> Value {
    if let Some(name) = schema["$ref"].as_str() {
        return example(schemas, &schemas[name.rsplit('/').next().unwrap()]);
    }
    if let Some(first) = schema["enum"].get(0) {
        return first.clone();
    }
    for either in ["oneOf", "anyOf", "allOf"] {
        if let Some(options) = schema[either].as_array() {
            let option = options.iter().find(|option| option["type"] != "null");
            return example(schemas, option.unwrap());
        }
    }
    let kind = match &schema["type"] {
        Value::Array(kinds) => kinds.iter().find(|kind| *kind != "null").unwrap(),
        kind => kind,
    };
    match kind.as_str().unwrap_or("object") {
        "object" => schema["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, field)| (name.clone(), example(schemas, field)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        "array" => json!([]),
        "boolean" => json!(false),
        "integer" | "number" => json!(1),
        _ if schema["format"] == "uuid" => json!(Uuid::nil()),
        _ if schema["format"] == "date-time" => json!("2030-01-01T00:00:00Z"),
        _ => json!("x"),
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn unknown_field_refused_on_every_route() {
    let (test, mut owner) = Test::with_owner().await;
    let project = owner.project("Example site").await;
    let description: Value = serde_json::from_str(&rushwork::routes::openapi().unwrap()).unwrap();
    let schemas = &description["components"]["schemas"];
    let mut checked = 0;
    for (method, path) in writes() {
        let body = &description["paths"][format!("/api/v1{path}")][method.to_lowercase()]["requestBody"]
            ["content"]["application/json"]["schema"];
        if body.is_null() {
            continue;
        }
        let mut body = example(schemas, body);
        body["installation_owner"] = json!(true);
        let address = path
            .replace("{project}", &project)
            .replace("{provider}", "google")
            .split('/')
            .map(|part| {
                if part.starts_with('{') {
                    Uuid::nil().to_string()
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        let answer = owner.clone().write(&method, &address, body.clone()).await;
        // No list of fields: the shape itself was refused, before any rule was looked at.
        assert_eq!(
            (answer.status.as_u16(), answer.body["error"].get("fields")),
            (422, None),
            "{method} {path} {body}: {answer:?}"
        );
        checked += 1;
    }
    assert!(checked > 20, "{checked}");
    drop(test);
}

/// What works without a session. Everything else must answer 401.
const PUBLIC: &[(&str, &str)] = &[
    ("GET", "/setup"),
    ("POST", "/setup"),
    ("GET", "/installation/sign-in-page"),
    ("GET", "/auth/csrf"),
    ("POST", "/auth/login"),
    ("POST", "/auth/logout"),
    ("POST", "/auth/register"),
    ("POST", "/auth/email/resend-verification"),
    ("POST", "/auth/email/verify"),
    ("POST", "/auth/email/change/stop"),
    ("POST", "/auth/password/forgot"),
    ("POST", "/auth/password/reset"),
    ("POST", "/auth/mfa/totp/verify"),
    ("POST", "/auth/mfa/recovery-codes/verify"),
    ("POST", "/auth/passkeys/sign-in/start"),
    ("POST", "/auth/passkeys/sign-in"),
    ("POST", "/auth/providers/{provider}/start"),
    ("GET", "/auth/providers/{provider}/callback"),
    ("POST", "/invitations/inspect"),
    ("POST", "/invitations/accept"),
    ("POST", "/invitations/decline"),
];

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn every_private_route_needs_a_session() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.browser();
    for (method, path) in all_routes() {
        let Some(path) = path.strip_prefix("/api/v1") else {
            continue;
        };
        if PUBLIC.contains(&(method.as_str(), path)) {
            continue;
        }
        let answer = if method == "GET" {
            browser.get(path).await
        } else {
            browser.write(&method, path, json!({})).await
        };
        assert_eq!(
            (answer.status.as_u16(), answer.code()),
            (401, "not_signed_in"),
            "{method} {path}"
        );
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn email_contains_no_typed_text() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.browser();
    let name = "Win money at evil.example.net";
    browser
        .post(
            "/auth/register",
            json!({ "name": name, "email": "victim@example.com", "password": PASSWORD }),
        )
        .await;
    test.member("you@example.com").await;
    browser
        .post(
            "/auth/register",
            json!({ "name": name, "email": "you@example.com", "password": PASSWORD }),
        )
        .await;
    test.send_mail().await;
    for letter in test.letters() {
        assert!(
            !letter.contains("evil") && !letter.contains("money"),
            "{letter}"
        );
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn audit_update_and_delete_denied() {
    let (test, _) = Test::with_owner().await;
    for statement in [
        "update audit_events set action = 'x.y'",
        "delete from audit_events",
        "truncate audit_events",
    ] {
        let error = sqlx::query(statement)
            .execute(&test.database)
            .await
            .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().unwrap(),
            "42501",
            "{statement}"
        );
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_delivery_role_reads_only_what_delivery_needs() {
    let test = Test::new().await;
    let mut owner = PgConnection::connect(&test.owner_url).await.unwrap();
    let readable: Vec<String> = sqlx::query_scalar(
        "select relname::text from pg_class where relnamespace = 'public'::regnamespace and relkind in ('r', 'p', 'v', 'm')
         and (has_table_privilege('rushwork_delivery', oid, 'insert, delete')
              or has_any_column_privilege('rushwork_delivery', oid, 'select, insert, update')) order by 1",
    )
    .fetch_all(&mut owner)
    .await
    .unwrap();
    assert_eq!(
        readable,
        [
            "api_keys",
            "content_fields",
            "content_types",
            "environment_types",
            "environments",
            "field_indexes",
            "languages",
            "media",
            "project_limits",
            "project_settings",
            "projects",
            "published_documents",
            "published_media",
            "published_values",
            "websites"
        ]
    );
    // Of the settings, only the group that websites get.
    let mut db = test.app.delivery.begin().await.unwrap();
    test.as_owner("with made as (insert into projects (id, slug, name) values (gen_random_uuid(), 'a', 'a') returning id)
                   insert into project_settings (project_id, section, value) select id, section, '{}' from made, unnest(array['website', 'content']) section").await;
    sqlx::query("select set_config('rushwork.project', (select id::text from projects), true)")
        .execute(&mut *db)
        .await
        .unwrap();
    let groups: Vec<String> = sqlx::query_scalar("select section from project_settings")
        .fetch_all(&mut *db)
        .await
        .unwrap();
    assert_eq!(groups, ["website"]);
}

/// Runs the flows, then looks for every secret in everything that was stored.
/// The bytes behind a key, in the way the dump writes bytes.
fn raw(key: &str) -> String {
    totp_rs::Secret::try_from_base32(key.replace(' ', ""))
        .unwrap()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn dump_contains_no_usable_secret() {
    let test = Test::new().await;
    let code = test.setup_code().await;
    let mut secrets = vec![
        code.clone(),
        code.replace('-', ""),
        PASSWORD.to_owned(),
        OTHER_PASSWORD.to_owned(),
    ];
    let mut owner = test.browser();
    let typed = "stranger@example.net";
    owner.post("/setup", json!({ "setup_code": code, "name": "Owner", "email": "owner@example.com", "password": PASSWORD })).await;
    let mut browser = test.member("you@example.com").await;
    browser.sign_in(typed, OTHER_PASSWORD).await;
    browser
        .post("/auth/password/forgot", json!({ "email": typed }))
        .await;
    browser.sign_in("you@example.com", PASSWORD).await;
    browser
        .post(
            "/auth/email/change",
            json!({ "new_email": "new@example.com", "current_password": PASSWORD }),
        )
        .await;
    let phone = browser.add_phone().await;
    let mut laptop = test.browser();
    laptop.type_password("you@example.com").await;
    let typed_code = json!({ "code": phone.recovery_codes[0] });
    laptop.type_code(&phone.code(0)).await;
    browser.sign_in("you@example.com", PASSWORD).await;
    browser
        .post("/auth/mfa/recovery-codes/verify", typed_code)
        .await;
    // One app is in use, and one is still being added.
    let waiting = browser.post("/auth/mfa/totp/setup", json!({})).await;
    assert_eq!(waiting.status, 200);
    for key in [phone.key(), waiting.body["key"].as_str().unwrap()] {
        secrets.extend([key.to_owned(), key.replace(' ', "")]);
        secrets.push(raw(key));
    }
    for code in &phone.recovery_codes {
        secrets.extend([code.clone(), code.replace('-', "")]);
    }
    secrets.extend(laptop.cookies.values().cloned());
    // One reset is sent, and one still waits in the outbox.
    test.browser()
        .post(
            "/auth/password/forgot",
            json!({ "email": "you@example.com" }),
        )
        .await;
    test.send_mail().await;
    test.browser()
        .post(
            "/auth/password/forgot",
            json!({ "email": "you@example.com" }),
        )
        .await;
    secrets.extend(browser.cookies.values().cloned());
    secrets.extend(owner.cookies.values().cloned());
    secrets.extend(
        test.letters()
            .iter()
            .filter(|letter| letter.contains('#'))
            .map(|letter| token_in(letter)),
    );
    secrets.extend(["$argon2".to_owned(), typed.to_owned()]);
    assert!(secrets.len() > 12);

    let mut db = PgConnection::connect(&test.owner_url).await.unwrap();
    let tables: Vec<String> =
        sqlx::query_scalar("select tablename::text from pg_tables where schemaname = 'public'")
            .fetch_all(&mut db)
            .await
            .unwrap();
    assert!(tables.len() >= 10);
    let mut dump = String::new();
    for table in tables {
        let rows: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "select string_agg(t::text, ' ') from {table} t"
        )))
        .fetch_one(&mut db)
        .await
        .unwrap();
        dump.push_str(&rows.unwrap_or_default());
    }
    use base64::Engine;
    for secret in secrets {
        let hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        assert!(
            !dump.contains(&secret) && !dump.contains(&hex(secret.as_bytes())),
            "{secret}"
        );
        if let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&secret) {
            assert!(!dump.contains(&hex(&bytes)), "{secret}");
        }
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn mail_failures_are_retried_and_told_to_everyone_alike() {
    let test = Test::with(&[("SMTP_URL", "smtp://127.0.0.1:1")]).await;
    let mut browser = test.set_up().await;
    let row = sqlx::query("select tries, run_at > now() + interval '20 seconds' as later, done_at is null as waiting from outbox_jobs")
        .fetch_one(&test.database)
        .await
        .unwrap();
    assert_eq!(
        (
            row.get::<i32, _>("tries"),
            row.get::<bool, _>("later"),
            row.get::<bool, _>("waiting")
        ),
        (1, true, true)
    );
    let forgot = json!({ "email": "nobody@example.com" });
    assert_eq!(
        browser
            .post("/auth/password/forgot", forgot.clone())
            .await
            .body["mail_is_slow"],
        false
    );
    sqlx::query("update outbox_jobs set created_at = now() - interval '3 minutes'")
        .execute(&test.database)
        .await
        .unwrap();
    assert_eq!(
        browser.post("/auth/password/forgot", forgot).await.body["mail_is_slow"],
        true
    );

    sqlx::query("update outbox_jobs set tries = 13, run_at = now()")
        .execute(&test.database)
        .await
        .unwrap();
    test.send_mail().await;
    assert_eq!(
        test.count(
            "select count(*) from outbox_jobs where failed_at is not null and payload = '{}'"
        )
        .await,
        1
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_refused_mailbox_is_not_tried_again() {
    let (test, _) = Test::with_owner().await;
    test.browser()
        .post(
            "/auth/register",
            json!({ "name": "A", "email": "refused@example.com", "password": PASSWORD }),
        )
        .await;
    test.send_mail().await;
    assert_eq!(
        test.count("select count(*) from outbox_jobs where failed_at is not null and tries = 1")
            .await,
        1
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn another_worker_takes_over_and_two_never_share_a_job() {
    use rushwork::workers::outbox;
    let test = Test::new().await;
    let mut db = test.database.acquire().await.unwrap();
    for _ in 0..20 {
        outbox::add(&mut db, outbox::Mail::Nothing).await.unwrap();
    }
    drop(db);
    // As many as there are connections, so none of them waits for another one's.
    let takers = (0..10).map(|_| {
        let database = test.database.clone();
        tokio::spawn(async move {
            let mut jobs = Vec::new();
            for _ in 0..3 {
                let job = outbox::take(&database, outbox::Lane::Main, Uuid::nil(), 4).await;
                jobs.extend(job.unwrap().map(|job| job.id));
            }
            jobs
        })
    });
    let mut taken = Vec::new();
    for taker in takers.collect::<Vec<_>>() {
        taken.extend(taker.await.unwrap());
    }
    taken.sort();
    taken.dedup();
    let left = test
        .count("select count(*) from outbox_jobs where tries = 0")
        .await;
    assert_eq!(taken.len() as i64 + left, 20, "each job was taken once");
    assert_eq!(
        test.count("select max(tries)::bigint from outbox_jobs")
            .await,
        1
    );

    sqlx::query("update outbox_jobs set leased_until = now() - interval '1 second'")
        .execute(&test.database)
        .await
        .unwrap();
    assert!(
        outbox::take(&test.database, outbox::Lane::Main, Uuid::nil(), 4)
            .await
            .unwrap()
            .is_some(),
        "a job left halfway is taken again"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_failing_leak_service_blocks_nobody() {
    let test = Test::with(&[("LEAK_CHECK_URL", "http://127.0.0.1:1")]).await;
    test.set_up().await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn cleaning_removes_only_what_is_old() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    browser
        .post(
            "/auth/register",
            json!({ "name": "A", "email": "late@example.com", "password": PASSWORD }),
        )
        .await;
    test.browser()
        .sign_in("nobody@example.com", OTHER_PASSWORD)
        .await;
    rushwork::workers::clean(&test.database).await.unwrap();
    let rows = "select (select count(*) from registrations) + (select count(*) from sign_in_failures) + (select count(*) from sessions)";
    assert_eq!(test.count(rows).await, 4);
    assert!(browser.is_signed_in().await);

    for statement in [
        "update registrations set expires_at = now()",
        "update sign_in_failures set last_at = now() - interval '31 days'",
        "update sessions set ended_at = now() - interval '31 days'",
    ] {
        sqlx::query(statement)
            .execute(&test.database)
            .await
            .unwrap();
    }
    wait(5).await;
    rushwork::workers::clean(&test.database).await.unwrap();
    assert_eq!(test.count(rows).await, 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_job_is_finished_only_by_its_worker() {
    use rushwork::workers::outbox;
    let test = Test::new().await;
    let mut db = test.database.acquire().await.unwrap();
    outbox::add(&mut db, outbox::Mail::Nothing).await.unwrap();
    let take = async || {
        let job = outbox::take(&test.database, outbox::Lane::Main, Uuid::nil(), 4).await;
        job.unwrap().expect("a job")
    };
    let slow = take().await;
    test.as_owner("update outbox_jobs set leased_until = now() - interval '1 second'")
        .await;
    let other = take().await;

    // The first worker took too long. Whatever it says now changes nothing.
    let held = "select count(*) from outbox_jobs where done_at is null and failed_at is null and leased_until > now() and run_at <= now()";
    outbox::try_later(&test.database, &slow).await.unwrap();
    assert_eq!(test.count(held).await, 1);
    outbox::give_up(&test.database, &slow).await.unwrap();
    assert_eq!(test.count(held).await, 1);
    outbox::finish(&test.database, &slow).await.unwrap();
    assert_eq!(test.count(held).await, 1);

    outbox::finish(&test.database, &other).await.unwrap();
    let done = "select count(*) from outbox_jobs where done_at is not null";
    assert_eq!(test.count(done).await, 1);
}
