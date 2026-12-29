//! Needs PostgreSQL with the three roles from docker/postgres/roles.sh.
//! Run with: cargo test --test database -- --ignored

mod common;

use common::Test;
use rushwork::{database, routes};
use secrecy::SecretString;
use sqlx::{Connection, PgConnection};
use tower::ServiceExt;

fn url(name: &str) -> String {
    dotenvy::dotenv().ok();
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

fn secret(name: &str) -> SecretString {
    url(name).into()
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn migrations_run_twice_and_the_server_becomes_ready() {
    database::migrate(&secret("DATABASE_MIGRATION_URL"))
        .await
        .unwrap();
    database::migrate(&secret("DATABASE_MIGRATION_URL"))
        .await
        .unwrap();

    let request = axum::http::Request::get("/health/ready")
        .body(axum::body::Body::empty())
        .unwrap();
    let test = Test::new().await;
    let answer = routes::router(test.app.clone())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_server_refuses_the_owner_role() {
    let error = database::connect(&secret("DATABASE_MIGRATION_URL"))
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("rushwork_app"), "{error}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn the_running_roles_cannot_change_tables() {
    database::migrate(&secret("DATABASE_MIGRATION_URL"))
        .await
        .unwrap();
    let mut app = PgConnection::connect(&url("DATABASE_URL")).await.unwrap();
    for statement in [
        "create table sneaky (id int)",
        "delete from _sqlx_migrations",
        "drop table _sqlx_migrations",
        "set role rushwork_owner",
    ] {
        let error = sqlx::query(statement).execute(&mut app).await.unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().unwrap(),
            "42501",
            "{statement}: {error}"
        );
    }
}
