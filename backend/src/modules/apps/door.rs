//! The way into a project for a program. It ends in the same `Member` that people get, so every handler
//! asks the same questions, and it never sees a cookie: `csrf::guard` removed them.

use std::collections::BTreeSet;

use axum::{
    extract::{FromRequestParts, RawPathParams},
    http::request::Parts,
};

use super::store::{self, START};
use crate::{
    App,
    error::Error,
    middleware::{client::Client, limiter::MINUTE},
    modules::{
        api_keys::secret::Code,
        projects::{
            self,
            access::{Member, ProjectDb, known, slug},
        },
    },
};

async fn refuse<T>(app: &App, client: &Client) -> Result<T, Error> {
    app.limit_network("wrong-token", client, 60, MINUTE).await?;
    Err(Error::KeyInvalid)
}

pub async fn open(parts: &mut Parts, app: &App, token: &str) -> Result<Member, Error> {
    let client = Client::from_request_parts(parts, app).await?;
    let Some(token) = Code::parse(START, token) else {
        return refuse(app, &client).await;
    };
    let found = store::find(&app.database, &token.finder).await?;
    let Some(found) = found.filter(|found| token.matches(&found.token_hash)) else {
        return refuse(app, &client).await;
    };
    app.limit("app", &found.id.to_string(), 300, MINUTE).await?;

    let params = RawPathParams::from_request_parts(parts, app)
        .await
        .map_err(|_| Error::NotFound)?;
    let project = projects::store::find(&app.database, &slug(&params)?, false).await?;
    // Another project gives the same answer as one that does not exist.
    let project = project
        .filter(|project| project.id == found.project_id)
        .ok_or(Error::NotFound)?;
    // Checked again here, so a word in the database alone never gives more than an app can have.
    let permissions: BTreeSet<_> = known(&found.permissions)
        .into_iter()
        .filter(|permission| permission.fits_an_app())
        .collect();
    let mut db = ProjectDb::open(&app.database, project.id).await?;
    if found.touch {
        store::touch(&mut db, found.id).await?;
    }
    let publishes_to = store::environments(&mut db, found.id).await?;
    db.commit().await?;
    Ok(Member::program(
        app,
        client,
        project,
        found.id,
        permissions,
        publishes_to,
    ))
}
