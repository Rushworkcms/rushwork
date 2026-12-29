//! Two-step codes, repeat checks, devices and the activity list, with the attacks on each.

mod common;

use common::{Answer, Browser, OTHER_PASSWORD, PASSWORD, Phone, Test};
use rushwork::{middleware::client::Client, modules::auth::application::two_step};
use serde_json::{Value, json};

const YOU: &str = "you@example.com";
const SESSION: &str = "__Host-cms_session";
const CHALLENGE: &str = "__Host-cms_challenge";

async fn person_with_phone() -> (Test, Browser, Phone) {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member(YOU).await;
    let phone = browser.add_phone().await;
    test.send_mail().await;
    (test, browser, phone)
}

async fn run(test: &Test, sql: &'static str) {
    sqlx::query(sql).execute(&test.database).await.unwrap();
}

/// Makes the codes of this moment usable again, instead of waiting half a minute.
async fn codes_unused(test: &Test) {
    run(test, "update mfa_authenticators set last_step = 0").await;
}

fn is(answer: &Answer, status: u16, code: &str) {
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (status, code),
        "{answer:?}"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn turning_it_on_and_signing_in_with_both_kinds_of_codes() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member(YOU).await;
    let mut other = test.browser();
    other.sign_in(YOU, PASSWORD).await;
    let old = browser.clone();

    let phone = browser.add_phone().await;
    assert!(browser.is_signed_in().await);
    assert!(
        !old.clone().is_signed_in().await,
        "the session has a new value"
    );
    assert!(!other.is_signed_in().await, "other devices are signed out");
    assert_eq!(phone.recovery_codes.len(), 10);
    assert!(test.letter().await.contains("Two-step codes are on"));

    let mut laptop = test.browser();
    laptop.type_password(YOU).await;
    assert!(!laptop.cookies.contains_key(SESSION) && laptop.cookies.contains_key(CHALLENGE));
    let answer = laptop.type_code(&phone.code(0)).await;
    assert_eq!(answer.body["email"], YOU, "{answer:?}");
    assert!(laptop.is_signed_in().await && !laptop.cookies.contains_key(CHALLENGE));
    assert!(test.letter().await.contains("New sign-in to your account"));

    // As people type it: small letters, spaces instead of dashes.
    let typed = phone.recovery_codes[3].to_lowercase().replace('-', " ");
    laptop.type_password(YOU).await;
    let answer = laptop
        .post("/auth/mfa/recovery-codes/verify", json!({ "code": typed }))
        .await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert!(test.letter().await.contains("A recovery code was used"));
    let security = laptop.get("/account/security").await.body;
    assert_eq!(security["two_step"]["recovery_codes_left"], 9);
    assert_eq!(
        (&security["devices"], &security["checked"]),
        (&json!(2), &json!(true))
    );

    laptop.type_password(YOU).await;
    let again = laptop
        .post("/auth/mfa/recovery-codes/verify", json!({ "code": typed }))
        .await;
    is(&again, 422, "code_invalid");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_owner_can_do_nothing_before_two_step_codes_are_on() {
    let test = Test::new().await;
    let mut owner = test.set_up().await;
    let person = owner.get("/auth/session").await.body;
    assert_eq!(person["two_step_missing"], true);
    for (method, path) in [
        ("GET", "/account/profile"),
        ("PATCH", "/account/profile"),
        ("GET", "/account/security"),
        ("GET", "/account/activity"),
        ("GET", "/auth/sessions"),
        ("POST", "/auth/sessions/revoke-all"),
        ("POST", "/auth/password/change"),
        ("POST", "/auth/email/change"),
        ("DELETE", "/auth/email/change"),
        ("POST", "/auth/email/change/confirm"),
        ("POST", "/auth/mfa/recovery-codes/regenerate"),
        ("POST", "/auth/mfa/disable"),
    ] {
        let answer = if method == "GET" {
            owner.get(path).await
        } else {
            owner.write(method, path, json!({})).await
        };
        is(&answer, 403, "two_step_required");
    }

    let limited = owner.clone();
    let phone = owner.add_phone().await;
    assert_eq!(
        owner.get("/auth/session").await.body["two_step_missing"],
        false
    );
    assert_eq!(owner.get("/account/profile").await.status, 200);
    assert!(!limited.clone().is_signed_in().await);

    let off = owner.post("/auth/mfa/disable", json!({})).await;
    is(&off, 409, "required_by_role");
    owner.type_password("owner@example.com").await;
    assert_eq!(owner.type_code(&phone.code(0)).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_unfinished_sign_in_opens_nothing() {
    let (test, browser, phone) = person_with_phone().await;
    let mut thief = test.browser();
    thief.type_password(YOU).await;
    let mut swapped = thief.clone();
    let challenge = thief.cookies[CHALLENGE].clone();
    swapped.cookies.insert(SESSION.into(), challenge);
    for browser in [&mut thief, &mut swapped] {
        for path in [
            "/auth/session",
            "/account/profile",
            "/account/security",
            "/account/activity",
            "/auth/sessions",
        ] {
            is(&browser.get(path).await, 401, "not_signed_in");
        }
        for path in [
            "/auth/step-up",
            "/auth/mfa/totp/setup",
            "/auth/mfa/totp/confirm",
        ] {
            let body = json!({ "password": PASSWORD, "code": phone.code(0) });
            assert_eq!(browser.post(path, body).await.status, 401, "{path}");
        }
    }
    assert_eq!(
        test.count("select count(*) from sessions where ended_at is null")
            .await,
        2,
        "the owner and this person, nobody else"
    );

    // A session is no challenge either, and without one there is nothing to finish.
    let mut session = test.browser();
    let value = browser.cookies[SESSION].clone();
    session.cookies.insert(CHALLENGE.into(), value);
    is(
        &session.type_code(&phone.code(0)).await,
        410,
        "attempt_over",
    );
    let mut nothing = test.browser();
    is(
        &nothing.type_code(&phone.code(0)).await,
        410,
        "attempt_over",
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn same_code_twice_fails() {
    let (test, _, phone) = person_with_phone().await;
    let (now, next) = (phone.code(0), phone.code(1));
    let mut first = test.browser();
    first.type_password(YOU).await;
    let mut second = test.browser();
    second.type_password(YOU).await;

    assert_eq!(first.type_code(&next).await.status, 200);
    is(&second.type_code(&next).await, 422, "code_invalid");
    // Seen over a shoulder, and typed after the newer one.
    is(&second.type_code(&now).await, 422, "code_invalid");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_same_code_in_parallel_gives_one_session() {
    let (test, _, phone) = person_with_phone().await;
    for (path, code) in [
        ("/auth/mfa/totp/verify", phone.code(0)),
        (
            "/auth/mfa/recovery-codes/verify",
            phone.recovery_codes[0].clone(),
        ),
    ] {
        let mut one = test.browser();
        one.type_password(YOU).await;
        let mut tries = Vec::new();
        for index in 0..4 {
            // Half of them share one challenge, the others have their own.
            let mut browser = if index < 2 {
                one.clone()
            } else {
                test.browser()
            };
            if index >= 2 {
                browser.type_password(YOU).await;
            }
            let body = json!({ "code": code });
            tries.push(tokio::spawn(async move {
                browser.post(path, body).await.status
            }));
        }
        let mut right = 0;
        for answer in tries {
            right += usize::from(answer.await.unwrap() == 200);
        }
        assert_eq!(right, 1, "{path}");
        run(&test, "delete from sign_in_failures").await;
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn five_tries_then_the_attempt_is_over() {
    let (test, _, phone) = person_with_phone().await;
    let mut thief = test.browser();
    thief.type_password(YOU).await;
    for _ in 0..4 {
        is(&thief.type_code(&phone.wrong()).await, 422, "code_invalid");
    }
    is(&thief.type_code(&phone.wrong()).await, 410, "attempt_over");
    is(&thief.type_code(&phone.code(0)).await, 410, "attempt_over");
    let letter = test.letter().await;
    assert!(letter.contains("Someone knows your password"));
    assert!(letter.contains("/forgot-password"));
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn fifty_codes_at_once_are_five_tries() {
    let (test, _, phone) = person_with_phone().await;
    let mut thief = test.browser();
    thief.type_password(YOU).await;
    let csrf = thief.csrf().await;
    let tries = (0..50).map(|index| {
        let mut thief = thief.clone();
        thief.address = format!("198.51.100.{index}");
        let (csrf, code) = (csrf.clone(), phone.wrong());
        tokio::spawn(async move {
            let request = thief
                .request("POST", "/auth/mfa/totp/verify")
                .header("origin", common::SITE)
                .header("x-csrf-token", csrf)
                .header("content-type", "application/json")
                .body(json!({ "code": code }).to_string().into())
                .unwrap();
            thief.send(request).await.status.as_u16()
        })
    });
    let mut refused = [0, 0];
    for answer in tries.collect::<Vec<_>>() {
        match answer.await.unwrap() {
            422 => refused[0] += 1,
            410 => refused[1] += 1,
            other => panic!("{other}"),
        }
    }
    assert_eq!(refused, [4, 46]);
    assert_eq!(
        test.count("select max(failures)::bigint from sign_in_challenges")
            .await,
        5
    );
    is(&thief.type_code(&phone.code(0)).await, 410, "attempt_over");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn knowing_the_password_gives_no_endless_tries() {
    let (test, mut browser, phone) = person_with_phone().await;
    run(&test, "delete from sign_in_failures").await;
    // A new attempt for every guess. Right passwords do not count, wrong codes do.
    for _ in 0..5 {
        let mut thief = test.browser();
        thief.type_password(YOU).await;
        is(&thief.type_code(&phone.wrong()).await, 422, "code_invalid");
    }
    let failures = "select count::bigint from sign_in_failures";
    assert_eq!(test.count(failures).await, 5);
    let mut thief = test.browser();
    let answer = thief.sign_in(YOU, PASSWORD).await;
    is(&answer, 401, "sign_in_failed");

    // The owner's own browser is not locked out by this.
    browser.type_password(YOU).await;
    assert_eq!(browser.type_code(&phone.code(0)).await.status, 200);

    // After 50 in total, only a known device or a new password helps.
    run(
        &test,
        "update sign_in_failures set count = 49, paused_until = null",
    )
    .await;
    thief.type_password(YOU).await;
    is(&thief.type_code(&phone.wrong()).await, 422, "code_invalid");
    run(&test, "update sign_in_failures set paused_until = null").await;
    is(&thief.type_code(&phone.code(1)).await, 410, "attempt_over");
    is(&thief.sign_in(YOU, PASSWORD).await, 401, "sign_in_failed");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_attempt_ends_with_time_and_with_every_change() {
    let (test, mut browser, phone) = person_with_phone().await;
    let mut slow = test.browser();
    slow.type_password(YOU).await;
    run(&test, "update sign_in_challenges set ends_at = now()").await;
    is(&slow.type_code(&phone.code(0)).await, 410, "attempt_over");

    slow.type_password(YOU).await;
    let change = json!({ "current_password": PASSWORD, "new_password": OTHER_PASSWORD });
    let changed = browser.post("/auth/password/change", change).await;
    assert_eq!(changed.status, 204, "{changed:?}");
    is(&slow.type_code(&phone.code(0)).await, 410, "attempt_over");

    slow.sign_in(YOU, OTHER_PASSWORD).await;
    run(&test, "update users set status = 'suspended'").await;
    is(&slow.type_code(&phone.code(0)).await, 410, "attempt_over");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_reset_still_asks_for_the_code() {
    let (test, _, phone) = person_with_phone().await;
    let mut browser = test.browser();
    browser
        .post("/auth/password/forgot", json!({ "email": YOU }))
        .await;
    let body = json!({ "token": test.token().await, "password": OTHER_PASSWORD });
    assert_eq!(browser.post("/auth/password/reset", body).await.status, 204);
    assert!(!browser.is_signed_in().await);
    let answer = browser.sign_in(YOU, OTHER_PASSWORD).await;
    assert_eq!(answer.body, json!({ "code_needed": true }));
    assert!(!browser.is_signed_in().await);
    assert_eq!(browser.type_code(&phone.code(0)).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn sensitive_changes_need_a_fresh_check() {
    let (test, mut browser, phone) = person_with_phone().await;
    let old = "update sessions set checked_at = now() - interval '11 minutes'";
    run(&test, old).await;
    let password = json!({ "current_password": PASSWORD, "new_password": OTHER_PASSWORD });
    let email = json!({ "current_password": PASSWORD, "new_email": "new@example.com" });
    for (path, body) in [
        ("/auth/mfa/totp/setup", json!({})),
        ("/auth/mfa/recovery-codes/regenerate", json!({})),
        ("/auth/mfa/disable", json!({})),
        ("/auth/password/change", password),
        ("/auth/email/change", email),
    ] {
        is(&browser.post(path, body).await, 403, "step_up_required");
    }

    for body in [
        json!({ "password": PASSWORD }),
        json!({ "password": PASSWORD, "code": phone.wrong() }),
        json!({ "password": OTHER_PASSWORD, "code": phone.code(0) }),
    ] {
        let answer = browser.post("/auth/step-up", body).await;
        is(&answer, 401, "sign_in_failed");
    }
    // The wrong password did not use up the code.
    let before = browser.clone();
    let right = json!({ "password": PASSWORD, "code": phone.code(0) });
    let answer = browser.post("/auth/step-up", right.clone()).await;
    assert_eq!(answer.status, 204, "{answer:?}");
    assert!(browser.is_signed_in().await && !before.clone().is_signed_in().await);
    let codes = browser
        .post("/auth/mfa/recovery-codes/regenerate", json!({}))
        .await;
    assert_eq!(codes.body["recovery_codes"].as_array().unwrap().len(), 10);
    assert!(test.letter().await.contains("You have new recovery codes"));

    // An old recovery code is dead, a new one works here too, and a sixth try has to wait.
    run(&test, old).await;
    let with = |code: &Value| json!({ "password": PASSWORD, "code": code });
    let answer = browser
        .post("/auth/step-up", with(&json!(phone.recovery_codes[0])))
        .await;
    is(&answer, 401, "sign_in_failed");
    let new = with(&codes.body["recovery_codes"][0]);
    is(&browser.post("/auth/step-up", new).await, 429, "too_many");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn without_an_app_the_password_is_the_whole_check() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member(YOU).await;
    run(
        &test,
        "update sessions set checked_at = now() - interval '11 minutes'",
    )
    .await;
    let setup = browser.post("/auth/mfa/totp/setup", json!({})).await;
    is(&setup, 403, "step_up_required");
    let answer = browser
        .post("/auth/step-up", json!({ "password": OTHER_PASSWORD }))
        .await;
    is(&answer, 401, "sign_in_failed");
    let answer = browser
        .post("/auth/step-up", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(answer.status, 204);
    browser.add_phone().await;

    let off = browser.post("/auth/mfa/disable", json!({})).await;
    assert_eq!(off.status, 204, "{off:?}");
    assert!(test.letter().await.contains("Two-step codes are off"));
    let rows = "select (select count(*) from mfa_authenticators) + (select count(*) from mfa_recovery_codes)";
    assert_eq!(
        test.count(rows).await,
        11,
        "only the installation owner's are left"
    );
    assert_eq!(browser.sign_in(YOU, PASSWORD).await.body["email"], YOU);
    let again = browser.post("/auth/mfa/disable", json!({})).await;
    is(&again, 404, "not_found");
    let codes = browser
        .post("/auth/mfa/recovery-codes/regenerate", json!({}))
        .await;
    is(&codes, 404, "not_found");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_old_app_works_until_the_new_one_has_proven_itself() {
    let (test, mut browser, old) = person_with_phone().await;
    let unused = browser.post("/auth/mfa/totp/setup", json!({})).await;
    let answer = browser.post("/auth/mfa/totp/setup", json!({})).await;
    let new = Phone::new(answer.body["key"].as_str().unwrap());
    let confirm = "/auth/mfa/totp/confirm";

    let forgotten = Phone::new(unused.body["key"].as_str().unwrap());
    for code in [forgotten.code(0), old.code(0)] {
        let answer = browser.post(confirm, json!({ "code": code })).await;
        is(&answer, 422, "code_invalid");
    }
    let mut laptop = test.browser();
    laptop.type_password(YOU).await;
    assert_eq!(laptop.type_code(&old.code(0)).await.status, 200);

    let (first, second) = (new.code(0), new.code(1));
    let answer = browser.post(confirm, json!({ "code": first })).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert!(!laptop.is_signed_in().await);
    assert!(
        test.letter()
            .await
            .contains("Your authenticator app was replaced")
    );
    laptop.type_password(YOU).await;
    is(&laptop.type_code(&old.code(1)).await, 422, "code_invalid");
    // The code that turned the app on is used up too.
    is(&laptop.type_code(&first).await, 422, "code_invalid");
    let used = json!({ "code": old.recovery_codes[0] });
    let answer = laptop.post("/auth/mfa/recovery-codes/verify", used).await;
    is(&answer, 422, "code_invalid");
    assert_eq!(laptop.type_code(&second).await.status, 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn adding_an_app_has_five_tries_and_half_an_hour() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member(YOU).await;
    let start = async |browser: &mut Browser| {
        let answer = browser.post("/auth/mfa/totp/setup", json!({})).await;
        assert!(
            answer.body["picture"]
                .as_str()
                .unwrap()
                .starts_with("M0 0h1v1h-1z")
        );
        Phone::new(answer.body["key"].as_str().unwrap())
    };
    let confirm = "/auth/mfa/totp/confirm";
    let phone = start(&mut browser).await;
    for _ in 0..5 {
        let answer = browser
            .post(confirm, json!({ "code": phone.wrong() }))
            .await;
        is(&answer, 422, "code_invalid");
    }
    let answer = browser
        .post(confirm, json!({ "code": phone.code(0) }))
        .await;
    is(&answer, 410, "attempt_over");

    let phone = start(&mut browser).await;
    run(&test, "update mfa_authenticators set created_at = now() - interval '31 minutes' where state = 'waiting'").await;
    let answer = browser
        .post(confirm, json!({ "code": phone.code(0) }))
        .await;
    is(&answer, 410, "attempt_over");
    assert_eq!(
        browser.sign_in(YOU, PASSWORD).await.body["email"],
        YOU,
        "still off"
    );

    // Two at once: one turns it on, and its recovery codes are the ones that count.
    let phone = start(&mut browser).await;
    let tries = [phone.code(0), phone.code(1)].map(|code| {
        let mut browser = browser.clone();
        tokio::spawn(async move { browser.post(confirm, json!({ "code": code })).await })
    });
    let mut right = 0;
    for answer in tries {
        right += usize::from(answer.await.unwrap().status == 200);
    }
    assert_eq!(right, 1);
    assert_eq!(
        test.count("select count(*) from mfa_recovery_codes").await,
        20
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_secret_copied_to_another_account_does_not_open() {
    let (test, _, phone) = person_with_phone().await;
    let mut victim = test.member("victim@example.com").await;
    let victims = victim.add_phone().await;
    run(&test, "update mfa_authenticators set encrypted_secret = (
            select a.encrypted_secret from mfa_authenticators a join users u on u.id = a.user_id where u.email like 'you%')").await;
    codes_unused(&test).await;
    let mut thief = test.browser();
    thief.type_password("victim@example.com").await;
    is(&thief.type_code(&phone.code(0)).await, 422, "code_invalid");
    is(
        &thief.type_code(&victims.code(0)).await,
        422,
        "code_invalid",
    );
    // Somebody else's recovery code is as wrong as an invented one.
    let answer = thief
        .post(
            "/auth/mfa/recovery-codes/verify",
            json!({ "code": phone.recovery_codes[0] }),
        )
        .await;
    is(&answer, 422, "code_invalid");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn devices_are_listed_and_signed_out_by_their_owner_only() {
    let (test, _) = Test::with_owner().await;
    let mut here = test.member(YOU).await;
    let mut there = test.browser();
    there.sign_in(YOU, PASSWORD).await;
    let mut stranger = test.member("other@example.com").await;

    let list = here.get("/auth/sessions").await.body;
    assert_eq!(list.as_array().unwrap().len(), 2, "{list}");
    assert_eq!(
        (&list[0]["current"], &list[1]["current"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(list[1]["name"], "Firefox on Linux");
    assert_eq!(list[1]["address"], json!(there.address));
    assert!(!list.to_string().contains("other"));

    let target = format!("/auth/sessions/{}", list[1]["id"].as_str().unwrap());
    let foreign = stranger.write("DELETE", &target, json!({})).await;
    let unknown = "/auth/sessions/01990000-0000-7000-8000-000000000000";
    let missing = stranger.write("DELETE", unknown, json!({})).await;
    is(&foreign, 404, "not_found");
    is(&missing, 404, "not_found");
    assert!(there.is_signed_in().await);

    assert_eq!(here.write("DELETE", &target, json!({})).await.status, 204);
    assert!(!there.is_signed_in().await && here.is_signed_in().await);
    is(
        &here.write("DELETE", &target, json!({})).await,
        404,
        "not_found",
    );
    // The browser is forgotten, so the next sign-in there is told to the person.
    test.send_mail().await;
    let letters = test.letters().len();
    there.sign_in(YOU, PASSWORD).await;
    assert!(test.letter().await.contains("New sign-in to your account"));
    assert_eq!(test.letters().len(), letters + 1);

    let answer = here.post("/auth/sessions/revoke-all", json!({})).await;
    assert_eq!(answer.status, 204);
    assert!(here.is_signed_in().await && !there.is_signed_in().await);
    assert!(stranger.is_signed_in().await, "only your own");
    assert_eq!(
        here.get("/auth/sessions")
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_activity_list_holds_your_own_events_page_by_page() {
    let (test, mut browser, phone) = person_with_phone().await;
    let mut other = test.member("other@example.com").await;
    let mut thief = test.browser();
    thief.sign_in(YOU, OTHER_PASSWORD).await;
    thief.type_password(YOU).await;
    thief.type_code(&phone.wrong()).await;
    browser.type_password(YOU).await;
    browser.type_code(&phone.code(0)).await;

    let list = browser.get("/account/activity").await.body["events"].clone();
    let actions: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "sign_in.with_code",
            "sign_in.code_refused",
            "sign_in.refused",
            "two_step.turned_on",
            "sign_in.succeeded",
            "account.created",
        ]
    );
    let keys: Vec<_> = list[0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["action", "address", "at", "device", "id"]);
    assert_eq!(list[1]["address"], json!(thief.address));
    assert!(browser.get("/account/security").await.body["refused_at"].is_string());

    let theirs = other.get("/account/activity").await.body["events"].clone();
    let foreign = format!(
        "/account/activity?before={}",
        theirs[0]["id"].as_str().unwrap()
    );
    assert_eq!(
        browser.get(&foreign).await.body,
        json!({ "events": [], "more": false })
    );

    run(&test, "insert into audit_events (id, at, action, target_type, target_id, device_label, address, request_id)
            select gen_random_uuid(), now(), 'sign_in.refused', 'user', u.id, 'Firefox on Linux', '192.0.2.1', gen_random_uuid()
            from users u, generate_series(1, 60) where u.email like 'you%'").await;
    let mut seen = std::collections::HashSet::new();
    let mut path = "/account/activity".to_owned();
    for (expected, more) in [(50, true), (16, false), (0, false)] {
        let page = browser.get(&path).await.body;
        assert_eq!(page["more"], more);
        let page = page["events"].as_array().unwrap();
        assert_eq!(page.len(), expected);
        seen.extend(page.iter().map(|event| event["id"].to_string()));
        if let Some(last) = page.last() {
            path = format!("/account/activity?before={}", last["id"].as_str().unwrap());
        }
    }
    assert_eq!(seen.len(), 66, "nothing twice and nothing left out");
    let answer = browser.get("/account/activity?user=x").await;
    is(&answer, 400, "bad_request");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_command_on_the_server_helps_after_a_lost_phone() {
    let (test, mut browser, _) = person_with_phone().await;
    let client = Client::on_the_server();
    let reset = async |email: &str| two_step::reset_on_server(&test.database, &client, email).await;
    assert_eq!(reset(" You@Example.com ").await, Ok(true));
    assert!(!browser.is_signed_in().await);
    assert!(
        test.letter()
            .await
            .contains("Your two-step codes were removed")
    );
    assert_eq!(browser.sign_in(YOU, PASSWORD).await.body["email"], YOU);
    assert_eq!(reset(YOU).await, Ok(false));
    assert_eq!(
        reset("nobody@example.com").await,
        Err(rushwork::error::Error::NotFound)
    );

    // The installation owner has to set them up again before anything else.
    assert_eq!(reset("owner@example.com").await, Ok(true));
    let mut owner = test.browser();
    let answer = owner.sign_in("owner@example.com", PASSWORD).await;
    assert_eq!(answer.body["two_step_missing"], true);
    is(
        &owner.get("/account/profile").await,
        403,
        "two_step_required",
    );
}
