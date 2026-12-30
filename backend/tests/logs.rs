//! What the server writes to its log. Only one test may live here, because a process has only one log.
//! Run with: cargo test --test logs -- --ignored

mod common;

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{Browser, PASSWORD, Test};
use serde_json::{Value, json};

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

async fn read_with(browser: &mut Browser, key: &str) -> StatusCode {
    let request = Request::get("/delivery/v1/key")
        .header(header::HOST, "cms.example.com")
        .header(header::AUTHORIZATION, format!("Bearer {key}"));
    browser
        .send(request.body(Body::empty()).unwrap())
        .await
        .status
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn no_secret_reaches_the_log() {
    // The most talkative level, also of the libraries.
    let log = Log::default();
    let copy = log.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || copy.clone())
        .init();

    let (test, mut owner) = Test::with_owner().await;
    let project = owner.project("Example site").await;
    let base = format!("/projects/{project}");
    let key = json!({ "name": "Server", "kind": "secret", "environment": "production", "drafts": false, "lifetime": "180_days" });
    let key = owner.post(&format!("{base}/keys"), key).await;
    let key = key.body["key"].as_str().unwrap().to_owned();
    assert_eq!(read_with(&mut test.browser(), &key).await, 200);
    let wrong = common::mistyped(&key);
    assert_eq!(read_with(&mut test.browser(), &wrong).await, 401);
    let pass = json!({ "environment": "production" });
    let pass = owner.post(&format!("{base}/explorer/pass"), pass).await;
    let pass = pass.body["pass"].as_str().unwrap().to_owned();
    assert_eq!(read_with(&mut test.browser(), &pass).await, 200);
    let hook = json!({ "name": "Website", "url": "https://www.example.com/marked-path", "environment": "production", "events": ["entry.published"] });
    let hook = owner.post(&format!("{base}/webhooks"), hook).await;
    let app = json!({ "name": "Translator", "permissions": ["content.read"] });
    let app = owner.post(&format!("{base}/apps"), app).await;
    let role = owner.role(&project, "Editor").await;
    let stranger = json!({ "email": "stranger@example.net", "role_id": role });
    owner.post(&format!("{base}/invitations"), stranger).await;
    let link = test.token().await;
    owner.get("/projects/names?search=marked-search").await;

    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let mut secrets = vec![
        key,
        wrong,
        pass,
        text(&hook.body["secret"]),
        text(&app.body["token"]),
        link,
        PASSWORD.to_owned(),
        owner.csrf().await,
        "stranger@example.net".to_owned(),
        "marked-path".to_owned(),
        "marked-search".to_owned(),
    ];
    secrets.extend(owner.cookies.values().cloned());
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(
        log.contains("/api/v1/projects/{project}/webhooks"),
        "the log works"
    );
    for secret in secrets {
        let place = log.find(&secret);
        let line = place.map(|at| log[..at].lines().count());
        assert_eq!(
            line,
            None,
            "a secret of {} letters is in the log",
            secret.len()
        );
    }
}
