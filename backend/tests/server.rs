//! Runs the real server on a real port. Needs no database.

mod common;

use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    routing::{get, post},
};
use rushwork::{App, config, routes, server};
use sqlx::postgres::PgPoolOptions;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::timeout,
};
use tower::ServiceExt;

struct Running {
    address: std::net::SocketAddr,
    stop: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

async fn start(routes: Router) -> Running {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let limits = server::Limits {
        headers: Duration::from_millis(400),
        connections: 4,
        shutdown: Duration::from_secs(2),
    };
    let task = tokio::spawn(server::run(listener, routes, limits, async {
        let _ = stopped.await;
    }));
    Running {
        address,
        stop: Some(stop),
        task,
    }
}

fn test_routes() -> Router {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Input {
        #[allow(dead_code)]
        name: String,
    }
    routes::with_layers(
        Router::new()
            .route("/echo", post(async |Json(_): Json<Input>| "ok"))
            .route(
                "/panic",
                get(async || -> &'static str { panic!("marked-secret") }),
            )
            .route(
                "/slow",
                get(async || {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    "finished"
                }),
            ),
    )
}

async fn send(address: std::net::SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    timeout(Duration::from_secs(5), stream.read_to_string(&mut answer))
        .await
        .unwrap()
        .unwrap();
    answer
}

fn get_request(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\nx-request-id: forged\r\n\r\n")
}

fn post_request(kind: &str, body: &str) -> String {
    format!(
        "POST /echo HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncontent-type: {kind}\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn every_error_has_the_same_format() {
    let server = start(test_routes()).await;
    let big = format!("{{\"name\":\"{}\"}}", "a".repeat(70 * 1024));
    let cases = [
        (
            get_request("/nowhere?token=marked-secret"),
            "404",
            "not_found",
        ),
        (get_request("/echo"), "405", "method_not_allowed"),
        (get_request("/panic"), "500", "internal"),
        (post_request("text/plain", "{}"), "415", "not_json"),
        (post_request("application/json", "{"), "400", "bad_request"),
        (
            post_request("application/json", r#"{"name":"a","owner":true}"#),
            "422",
            "invalid_fields",
        ),
        (post_request("application/json", &big), "413", "too_large"),
    ];
    for (request, status, code) in cases {
        let answer = send(server.address, &request).await;
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let body: serde_json::Value =
            serde_json::from_str(body).unwrap_or_else(|_| panic!("{answer}"));
        assert!(head.starts_with(&format!("HTTP/1.1 {status}")), "{answer}");
        assert_eq!(body["error"]["code"], code);
        let id = body["error"]["request_id"].as_str().unwrap();
        assert!(head.contains(&format!("x-request-id: {id}")), "{answer}");
        assert!(
            !answer.contains("forged") && !answer.contains("marked-secret"),
            "{answer}"
        );
    }
}

#[tokio::test]
async fn answers_carry_safe_headers() {
    let server = start(test_routes()).await;
    let answer = send(
        server.address,
        &post_request("application/json", r#"{"name":"a"}"#),
    )
    .await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    for header in [
        "cache-control: no-store",
        "x-content-type-options: nosniff",
        "referrer-policy: no-referrer",
        "content-security-policy: default-src 'none'; frame-ancestors 'none'",
    ] {
        assert!(answer.contains(header), "{header} is missing in {answer}");
    }
}

#[tokio::test]
async fn slow_and_silent_clients_are_cut_off() {
    let server = start(test_routes()).await;
    for start_of_request in ["", "GET / HTTP/1.1\r\nhost:"] {
        let began = Instant::now();
        let mut stream = TcpStream::connect(server.address).await.unwrap();
        stream.write_all(start_of_request.as_bytes()).await.unwrap();
        let mut rest = Vec::new();
        timeout(Duration::from_secs(3), stream.read_to_end(&mut rest))
            .await
            .expect("the connection stayed open")
            .unwrap();
        assert!(began.elapsed() < Duration::from_secs(2));
    }
}

#[tokio::test]
async fn a_kept_connection_is_closed_when_idle() {
    let server = start(test_routes()).await;
    let mut stream = TcpStream::connect(server.address).await.unwrap();
    stream
        .write_all(b"GET /nowhere HTTP/1.1\r\nhost: x\r\n\r\n")
        .await
        .unwrap();
    let mut rest = Vec::new();
    timeout(Duration::from_secs(3), stream.read_to_end(&mut rest))
        .await
        .expect("the connection stayed open")
        .unwrap();
}

#[tokio::test]
async fn full_connection_slots_free_themselves() {
    let server = start(test_routes()).await;
    let mut silent = Vec::new();
    for _ in 0..4 {
        silent.push(TcpStream::connect(server.address).await.unwrap());
    }
    let answer = send(server.address, &get_request("/nowhere")).await;
    assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
}

#[tokio::test]
async fn a_stop_signal_lets_open_requests_finish() {
    let mut server = start(test_routes()).await;
    let address = server.address;
    let open = tokio::spawn(async move { send(address, &get_request("/slow")).await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    server.stop.take().unwrap().send(()).unwrap();
    assert!(open.await.unwrap().ends_with("finished"));
    timeout(Duration::from_secs(3), server.task)
        .await
        .expect("the server did not stop")
        .unwrap();
    assert!(TcpStream::connect(address).await.is_err());
}

#[tokio::test]
async fn not_ready_without_postgresql_but_still_alive() {
    let settings = config::Settings::read(&|name| match name {
        "RUSHWORK_PUBLIC_URL" => Some("https://cms.example.com".to_owned()),
        "DATABASE_URL" | "DATABASE_DELIVERY_URL" => Some("unused".to_owned()),
        "RUSHWORK_PASSWORD_KEY" => Some(common::key(1)),
        "RUSHWORK_TWO_STEP_KEY" => Some(common::key(2)),
        "RUSHWORK_SIGNING_KEY" => Some(common::key(3)),
        _ => None,
    })
    .unwrap();
    let database = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy("postgres://nobody:marked-secret@127.0.0.1:1/none")
        .unwrap();
    let server = start(routes::router(
        App::new(settings, database.clone(), database, None).unwrap(),
    ))
    .await;

    let ready = send(server.address, &get_request("/health/ready")).await;
    assert!(
        ready.starts_with("HTTP/1.1 503") && ready.contains("\"unavailable\""),
        "{ready}"
    );
    assert!(
        !ready.contains("marked-secret") && !ready.contains("127.0.0.1"),
        "{ready}"
    );
    let live = send(server.address, &get_request("/health/live")).await;
    assert!(live.starts_with("HTTP/1.1 204"), "{live}");
}

#[tokio::test(start_paused = true)]
async fn a_request_that_never_ends_is_answered() {
    let routes =
        routes::with_layers(Router::new().route("/forever", get(std::future::pending::<()>)));
    let request = axum::http::Request::get("/forever")
        .body(axum::body::Body::empty())
        .unwrap();
    let answer = timeout(routes::MAX_TIME * 2, routes.oneshot(request))
        .await
        .expect("no answer")
        .unwrap();
    assert_eq!(answer.status(), 503);
}

#[test]
fn the_committed_api_description_is_current() {
    let committed = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../content/openapi.json"
    ))
    .unwrap();
    assert_eq!(
        committed.trim(),
        routes::openapi().unwrap().trim(),
        "Run: cargo run -- openapi > ../content/openapi.json"
    );
    // Events and permissions are made by macros, and a derive described them by their names in Rust.
    for real in ["\"entry.published\"", "\"content.publish\""] {
        assert!(committed.contains(real), "{real} is missing");
    }
    assert!(!committed.contains("\"ContentPublish\""));

    // The reference pages of the docs follow each of these.
    let description: serde_json::Value = serde_json::from_str(&committed).unwrap();
    let schemas = &description["components"]["schemas"];
    for name in committed
        .split("\"#/components/schemas/")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
    {
        assert!(
            schemas.get(name).is_some(),
            "{name} is named but not described"
        );
    }
}
