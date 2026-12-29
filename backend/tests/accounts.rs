//! Whole flows, from request to email. Run with: cargo test --test accounts -- --ignored

mod common;

use common::{LEAKED, OTHER_PASSWORD, PASSWORD, Test, key, token_in};
use rushwork::{error::Error, middleware::client::Client, modules::auth::application::devices};
use serde_json::json;

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn setup_needs_the_code_and_closes_for_good() {
    let test = Test::new().await;
    let mut browser = test.browser();
    assert_eq!(browser.get("/setup").await.status, 204);

    let form = |code: &str| json!({ "setup_code": code, "name": "Site Owner", "email": "owner@example.com", "password": PASSWORD });
    let answer = browser
        .post("/setup", form("ABCDE-ABCDE-ABCDE-ABCDE"))
        .await;
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (403, "setup_code_invalid")
    );

    let code = test.setup_code().await;
    let answer = browser.post("/setup", form(&code.to_lowercase())).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    assert_eq!(answer.body["installation_owner"], true);
    assert_eq!(answer.body["email_confirmed"], false);
    assert!(browser.is_signed_in().await);

    assert_eq!(browser.get("/setup").await.status, 404);
    assert_eq!(
        browser.post("/setup", form(&code)).await.status,
        404,
        "second_setup_fails"
    );
    let hash = rushwork::modules::auth::domain::typed_code::hash("x");
    assert!(
        !rushwork::modules::installation::save_setup_code(&test.database, hash)
            .await
            .unwrap()
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_old_setup_code_does_not_work() {
    let test = Test::new().await;
    let code = test.setup_code().await;
    sqlx::query("update installation set setup_code_ends_at = now()")
        .execute(&test.database)
        .await
        .unwrap();
    let body = json!({ "setup_code": code, "name": "Site Owner", "email": "owner@example.com", "password": PASSWORD });
    assert_eq!(
        test.browser().post("/setup", body).await.code(),
        "setup_code_invalid"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn register_confirm_sign_in_and_out() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.browser();
    let body = json!({ "name": "Your Name", "email": "You@Example.com", "password": PASSWORD });
    assert_eq!(browser.post("/auth/register", body).await.status, 202);
    assert_eq!(
        test.count("select count(*) from users").await,
        1,
        "no account before the address is proven"
    );
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        401
    );

    let letter = test.letter().await;
    assert!(
        letter.contains("To: You@Example.com")
            && letter.contains("https://cms.example.com/confirm-email#"),
        "{letter}"
    );
    let token = token_in(&letter);
    let answer = browser
        .post(
            "/auth/email/verify",
            json!({ "token": token, "password": OTHER_PASSWORD }),
        )
        .await;
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (401, "sign_in_failed")
    );
    let confirm = json!({ "token": token, "password": PASSWORD });
    assert_eq!(
        browser
            .post("/auth/email/verify", confirm.clone())
            .await
            .status,
        204
    );
    assert_eq!(
        browser.post("/auth/email/verify", confirm).await.code(),
        "link_invalid",
        "works once"
    );

    let answer = browser.sign_in("YOU@example.com", PASSWORD).await;
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.body["name"], "Your Name");
    assert!(
        answer.headers["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=86400")
    );
    let letter = test.letter().await;
    assert!(
        letter.contains("Subject: New sign-in to your account")
            && letter.contains("Firefox on Linux"),
        "{letter}"
    );

    assert_eq!(browser.post("/auth/logout", json!(null)).await.status, 204);
    assert!(!browser.is_signed_in().await);
    let before = test.letters().len();
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        200
    );
    test.send_mail().await;
    assert_eq!(
        test.letters().len(),
        before,
        "a known device sends no email"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_form_reports_every_problem_at_once() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.browser();
    let answer = browser
        .post(
            "/auth/register",
            json!({ "name": " ", "email": "you@example", "password": "short" }),
        )
        .await;
    assert_eq!(answer.status, 422);
    assert_eq!(
        answer.body["error"]["fields"],
        json!({ "name": "required", "email": "invalid_email", "password": "too_short" })
    );

    let body = |password: &str| json!({ "name": "Your Name", "email": "you@example.com", "password": password });
    let answer = browser.post("/auth/register", body(LEAKED)).await;
    assert_eq!(
        answer.body["error"]["fields"]["password"], "leaked",
        "leaked_password_refused"
    );
    let answer = browser
        .post("/auth/register", body("cms.example.com 2026"))
        .await;
    assert_eq!(answer.body["error"]["fields"]["password"], "too_common");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn registration_follows_the_setting() {
    for mode in ["invite", "closed"] {
        let test = Test::with(&[("REGISTRATION_MODE", mode)]).await;
        test.set_up().await;
        let mut browser = test.browser();
        let body = json!({ "name": "Your Name", "email": "you@example.com", "password": PASSWORD });
        assert_eq!(
            browser.post("/auth/register", body).await.code(),
            "registration_closed"
        );
        assert_eq!(
            browser.get("/installation/sign-in-page").await.body["registration_open"],
            false
        );
    }
    // Open, but without an owner nobody would run the place.
    let test = Test::new().await;
    let body = json!({ "name": "Your Name", "email": "you@example.com", "password": PASSWORD });
    assert_eq!(
        test.browser().post("/auth/register", body).await.code(),
        "registration_closed"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn sending_again_makes_the_older_link_useless() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.browser();
    browser
        .post(
            "/auth/register",
            json!({ "name": "Your Name", "email": "you@example.com", "password": PASSWORD }),
        )
        .await;
    let old = test.token().await;
    assert_eq!(
        browser
            .post(
                "/auth/email/resend-verification",
                json!({ "email": "you@example.com" })
            )
            .await
            .status,
        202
    );
    let new = test.token().await;
    let verify = |token: &str| json!({ "token": token, "password": PASSWORD });
    assert_eq!(
        browser
            .post("/auth/email/verify", verify(&old))
            .await
            .code(),
        "link_invalid"
    );
    assert_eq!(
        browser
            .post("/auth/email/verify", verify(&new))
            .await
            .status,
        204
    );

    // Three messages an hour to one mailbox. The answer stays the same.
    browser
        .post(
            "/auth/register",
            json!({ "name": "A", "email": "flood@example.com", "password": PASSWORD }),
        )
        .await;
    test.send_mail().await;
    let before = test.letters().len();
    for _ in 0..5 {
        assert_eq!(
            browser
                .post(
                    "/auth/email/resend-verification",
                    json!({ "email": "flood@example.com" })
                )
                .await
                .status,
            202
        );
    }
    test.send_mail().await;
    assert_eq!(test.letters().len(), before + 2);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_owner_confirms_the_address_before_a_reset_works() {
    let test = Test::new().await;
    let mut owner = test.set_up().await;
    let confirm = token_in(&test.letters()[0]);
    owner.add_phone().await;
    assert!(
        test.letter().await.contains("Two-step codes are on"),
        "warnings do not wait for the confirmation"
    );
    let before = test.letters().len();
    let forgot = json!({ "email": "owner@example.com" });
    assert_eq!(
        owner
            .post("/auth/password/forgot", forgot.clone())
            .await
            .status,
        202
    );
    test.send_mail().await;
    assert_eq!(
        test.letters().len(),
        before,
        "an unproven address gets no reset link"
    );

    assert_eq!(
        owner
            .post(
                "/auth/email/verify",
                json!({ "token": confirm, "password": PASSWORD })
            )
            .await
            .status,
        204
    );
    assert_eq!(
        owner.get("/auth/session").await.body["email_confirmed"],
        true
    );
    owner.post("/auth/password/forgot", forgot).await;
    assert!(test.letter().await.contains("/reset-password#"));
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_reset_ends_everything_that_was_open() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let mut second = test.browser();
    assert_eq!(
        second.sign_in("you@example.com", PASSWORD).await.status,
        200
    );
    browser
        .post(
            "/auth/email/change",
            json!({ "new_email": "new@example.com", "current_password": PASSWORD }),
        )
        .await;
    test.send_mail().await;
    let letters = test.letters();
    let change = letters
        .iter()
        .find(|letter| letter.contains("/change-email#"))
        .map(|letter| token_in(letter))
        .unwrap();

    let mut stranger = test.browser();
    stranger
        .post(
            "/auth/password/forgot",
            json!({ "email": "you@example.com" }),
        )
        .await;
    let first = test.token().await;
    stranger
        .post(
            "/auth/password/forgot",
            json!({ "email": "you@example.com" }),
        )
        .await;
    let token = test.token().await;
    let reset = |token: &str, password: &str| json!({ "token": token, "password": password });
    assert_eq!(
        stranger
            .post("/auth/password/reset", reset(&first, OTHER_PASSWORD))
            .await
            .code(),
        "link_invalid",
        "only the newest link"
    );
    assert_eq!(
        stranger
            .post("/auth/password/reset", reset(&token, LEAKED))
            .await
            .status,
        422
    );
    let answer = stranger
        .post("/auth/password/reset", reset(&token, OTHER_PASSWORD))
        .await;
    assert_eq!(
        answer.status, 204,
        "a refused password does not use up the link: {answer:?}"
    );
    assert_eq!(
        stranger
            .post("/auth/password/reset", reset(&token, PASSWORD))
            .await
            .code(),
        "link_invalid",
        "reset_link_works_once"
    );

    assert!(
        !browser.is_signed_in().await
            && !second.is_signed_in().await
            && !stranger.is_signed_in().await
    );
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        401
    );
    assert_eq!(
        browser
            .sign_in("you@example.com", OTHER_PASSWORD)
            .await
            .status,
        200
    );
    let answer = browser
        .post("/auth/email/change/confirm", json!({ "token": change }))
        .await;
    assert_eq!(
        answer.code(),
        "link_invalid",
        "a reset cancels a waiting email change"
    );
    test.send_mail().await;
    assert!(
        test.letters()
            .iter()
            .any(|letter| letter.contains("Subject: Your password was changed"))
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn an_old_reset_link_does_not_work() {
    let (test, _) = Test::with_owner().await;
    test.member("you@example.com").await;
    let mut browser = test.browser();
    browser
        .post(
            "/auth/password/forgot",
            json!({ "email": "you@example.com" }),
        )
        .await;
    let token = test.token().await;
    let minutes: f64 = sqlx::query_scalar(
        "select extract(epoch from expires_at - now())::float8 / 60 from email_action_tokens where purpose = 'reset'",
    )
    .fetch_one(&test.database)
    .await
    .unwrap();
    assert!((29.0..=30.0).contains(&minutes), "{minutes}");
    sqlx::query("update email_action_tokens set expires_at = now()")
        .execute(&test.database)
        .await
        .unwrap();
    let answer = browser
        .post(
            "/auth/password/reset",
            json!({ "token": token, "password": OTHER_PASSWORD }),
        )
        .await;
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (410, "link_invalid")
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn changing_the_password_keeps_only_this_device() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let mut second = test.browser();
    second.sign_in("you@example.com", PASSWORD).await;
    let old_value = browser.cookies["__Host-cms_session"].clone();

    let change =
        |current: &str, new: &str| json!({ "current_password": current, "new_password": new });
    assert_eq!(
        browser
            .post(
                "/auth/password/change",
                change(OTHER_PASSWORD, OTHER_PASSWORD)
            )
            .await
            .code(),
        "sign_in_failed"
    );
    let answer = browser
        .post("/auth/password/change", change(PASSWORD, "Your Name 2026!"))
        .await;
    assert_eq!(answer.body["error"]["fields"]["new_password"], "too_common");
    assert_eq!(
        browser
            .post("/auth/password/change", change(PASSWORD, OTHER_PASSWORD))
            .await
            .status,
        204
    );

    assert!(browser.is_signed_in().await && !second.is_signed_in().await);
    assert_ne!(browser.cookies["__Host-cms_session"], old_value);
    browser
        .cookies
        .insert("__Host-cms_session".into(), old_value);
    assert!(!browser.is_signed_in().await, "the old value is dead");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn changing_the_email_needs_the_new_mailbox_and_the_session() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let change =
        |email: &str, password: &str| json!({ "new_email": email, "current_password": password });
    assert_eq!(
        browser
            .post(
                "/auth/email/change",
                change("new@example.com", OTHER_PASSWORD)
            )
            .await
            .code(),
        "sign_in_failed"
    );
    let answer = browser
        .post("/auth/email/change", change("YOU@example.com", PASSWORD))
        .await;
    assert_eq!(answer.body["error"]["fields"]["new_email"], "same_email");
    assert_eq!(
        browser
            .post("/auth/email/change", change("new@example.com", PASSWORD))
            .await
            .status,
        202
    );

    let before = test.letters().len();
    test.send_mail().await;
    let letters = test.letters();
    let find = |to: &str| {
        letters[before..]
            .iter()
            .find(|letter| letter.contains(&format!("To: {to}")))
            .unwrap()
            .clone()
    };
    let (confirm, warning) = (find("new@example.com"), find("you@example.com"));
    assert!(warning.contains("/stop-email-change#") && !warning.contains("new@example.com"));
    let profile = browser.get("/account/profile").await.body;
    assert_eq!(
        (profile["email"].as_str(), profile["new_email"].as_str()),
        (Some("you@example.com"), Some("new@example.com"))
    );

    let token = json!({ "token": token_in(&confirm) });
    assert_eq!(
        test.browser()
            .post("/auth/email/change/confirm", token.clone())
            .await
            .code(),
        "not_signed_in"
    );
    let mut other = test.member("other@example.com").await;
    assert_eq!(
        other
            .post("/auth/email/change/confirm", token.clone())
            .await
            .code(),
        "link_invalid",
        "another person's session"
    );
    let answer = browser.post("/auth/email/change/confirm", token).await;
    assert_eq!(
        answer.status, 204,
        "a wrong person did not use up the link: {answer:?}"
    );
    assert!(browser.is_signed_in().await);
    assert_eq!(
        browser.get("/account/profile").await.body["email"],
        "new@example.com"
    );
    assert_eq!(
        test.browser()
            .sign_in("you@example.com", PASSWORD)
            .await
            .status,
        401
    );
    assert_eq!(
        test.browser()
            .sign_in("new@example.com", PASSWORD)
            .await
            .status,
        200
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_waiting_email_change_can_be_stopped() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let ask = json!({ "new_email": "new@example.com", "current_password": PASSWORD });
    let start = test.letters().len();

    browser.post("/auth/email/change", ask.clone()).await;
    test.send_mail().await;
    let letters = test.letters();
    let token = |path: &str| {
        letters[start..]
            .iter()
            .find(|letter| letter.contains(path))
            .map(|letter| token_in(letter))
            .unwrap()
    };
    let (confirm, stop) = (token("/change-email#"), token("/stop-email-change#"));
    assert_eq!(
        test.browser()
            .post("/auth/email/change/stop", json!({ "token": stop }))
            .await
            .status,
        204
    );
    assert_eq!(
        browser
            .post("/auth/email/change/confirm", json!({ "token": confirm }))
            .await
            .code(),
        "link_invalid"
    );

    browser.post("/auth/email/change", ask).await;
    assert_eq!(
        browser
            .write("DELETE", "/auth/email/change", json!(null))
            .await
            .status,
        204
    );
    assert!(browser.get("/account/profile").await.body["new_email"].is_null());
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_name_can_be_changed_and_nothing_else() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let answer = browser
        .write("PATCH", "/account/profile", json!({ "name": " New Name " }))
        .await;
    assert_eq!(answer.body["name"], "New Name");
    let answer = browser
        .write(
            "PATCH",
            "/account/profile",
            json!({ "name": "A", "installation_owner": true }),
        )
        .await;
    assert_eq!(answer.status, 422);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn sessions_end_by_themselves() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let set = async |sql: &'static str| sqlx::query(sql).execute(&test.database).await.unwrap();

    set("update sessions set last_seen_at = now() - interval '59 minutes', idle_ends_at = now() + interval '1 minute'").await;
    assert!(browser.is_signed_in().await);
    let left = test
        .count("select extract(epoch from max(idle_ends_at) - now())::bigint / 60 from sessions")
        .await;
    assert!(left >= 58, "using it moves the end: {left} minutes left");
    set("update sessions set idle_ends_at = now()").await;
    assert!(!browser.is_signed_in().await, "an hour without activity");

    browser.sign_in("you@example.com", PASSWORD).await;
    set("update sessions set ends_at = now()").await;
    assert!(!browser.is_signed_in().await, "a day in total");

    browser.sign_in("you@example.com", PASSWORD).await;
    set("update users set status = 'suspended'").await;
    assert!(!browser.is_signed_in().await, "a suspended account");
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.code(),
        "sign_in_failed"
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn a_new_password_key_moves_each_password_at_sign_in() {
    let (test, _) = Test::with_owner().await;
    test.member("you@example.com").await;
    let new = [
        ("RUSHWORK_PASSWORD_KEY", key(9)),
        ("RUSHWORK_PASSWORD_KEY_OLD", key(1)),
    ];
    let mut browser = Test::browser_for(test.restarted(&new).await);
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        200
    );
    let keys: i64 = test
        .count("select count(distinct key_id) from password_credentials")
        .await;
    assert_eq!(keys, 2, "one moved, the owner not yet");
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        200
    );
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_server_can_sign_out_and_suspend_an_account() {
    let (test, _) = Test::with_owner().await;
    let mut browser = test.member("you@example.com").await;
    let client = Client::on_the_server();
    let open =
        async |email: &str, open| devices::set_open(&test.database, &client, email, open).await;

    devices::sign_out_on_server(&test.database, &client, " You@Example.com ")
        .await
        .unwrap();
    assert!(!browser.is_signed_in().await);
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        200
    );

    assert_eq!(open("you@example.com", false).await, Ok(true));
    assert_eq!(open("you@example.com", false).await, Ok(false));
    assert!(!browser.is_signed_in().await);
    let refused = browser.sign_in("you@example.com", PASSWORD).await;
    assert_eq!(
        (refused.status.as_u16(), refused.code()),
        (401, "sign_in_failed")
    );

    assert_eq!(open("you@example.com", true).await, Ok(true));
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.status,
        200
    );
    assert_eq!(
        open("nobody@example.com", false).await,
        Err(Error::NotFound)
    );
    assert!(matches!(
        open("owner@example.com", false).await,
        Err(Error::Conflict("server_owner", _))
    ));
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn two_step_codes_can_be_asked_of_everyone() {
    let test = Test::with(&[("TWO_STEP_CODES", "everyone")]).await;
    test.set_up().await;
    let mut browser = test.member("you@example.com").await;
    assert_eq!(
        browser.sign_in("you@example.com", PASSWORD).await.body["two_step_missing"],
        true
    );
    let answer = browser.get("/projects").await;
    assert_eq!(
        (answer.status.as_u16(), answer.code()),
        (403, "two_step_required")
    );
}
