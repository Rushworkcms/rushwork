use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;

use super::{
    audit::{self, Action},
    auth::domain::{fields, provider::Provider},
    projects::access::ServerOwner,
};
use crate::{
    App,
    config::Registration,
    error::{Error, ErrorBody},
    form::Form,
    middleware::client::Client,
};

#[derive(sqlx::FromRow)]
pub struct Installation {
    pub public_name: String,
    pub sentence: String,
    pub sign_in_layout: String,
    pub set_up: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SignInPage {
    #[schema(example = "Rushwork")]
    pub name: String,
    pub sentence: String,
    /// `split` or `centered`
    #[schema(example = "split")]
    pub layout: String,
    /// Whether anyone may create an account.
    pub registration_open: bool,
    /// Whether browsers offer passkeys at this address.
    pub passkeys: bool,
    /// Who else can say who you are.
    pub providers: Vec<Provider>,
    /// False until the first owner exists.
    pub set_up: bool,
}

pub async fn read(database: &PgPool) -> Result<Installation, Error> {
    let row = sqlx::query_as(
        "select public_name, sentence, sign_in_layout, setup_done_at is not null as set_up from installation",
    );
    Ok(row.fetch_one(database).await?)
}

pub fn registration_open(app: &App, installation: &Installation) -> bool {
    installation.set_up && app.settings.registration == Registration::Open
}

/// What the signed-out pages show.
#[utoipa::path(get, path = "/api/v1/installation/sign-in-page", tag = "Installation", responses(
    (status = 200, body = SignInPage)
))]
pub async fn sign_in_page(State(app): State<App>) -> Result<Json<SignInPage>, Error> {
    let installation = read(&app.database).await?;
    Ok(Json(SignInPage {
        registration_open: registration_open(&app, &installation),
        passkeys: app.passkeys.is_some(),
        providers: app.providers.list.iter().map(|one| one.provider).collect(),
        set_up: installation.set_up,
        name: installation.public_name,
        sentence: installation.sentence,
        layout: installation.sign_in_layout,
    }))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeSignInPage {
    pub name: String,
    pub sentence: String,
    pub layout: Layout,
}

#[derive(Clone, Copy, Debug, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Layout {
    Split,
    Centered,
}

/// Change how the signed-out pages look. Never what they check.
#[utoipa::path(patch, path = "/api/v1/installation/sign-in-page", tag = "Installation", request_body = ChangeSignInPage, responses(
    (status = 200, body = SignInPage),
    (status = 404, body = ErrorBody, description = "You do not run this server"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change_sign_in_page(
    State(app): State<App>,
    client: Client,
    ServerOwner(current): ServerOwner,
    Json(input): Json<ChangeSignInPage>,
) -> Result<Json<SignInPage>, Error> {
    let short = |text: String, most: usize| {
        if text.chars().count() > most {
            Err("too_long")
        } else {
            Ok(text)
        }
    };
    let mut form = Form::default();
    let name = fields::name(&input.name).and_then(|name| short(name, 40));
    let name = form.read("name", name);
    let sentence = match input.sentence.trim() {
        "" => Ok(String::new()),
        text if text.chars().any(char::is_control) => Err("invalid_name"),
        text => short(text.to_owned(), 120),
    };
    let sentence = form.read("sentence", sentence);
    let (Some(name), Some(sentence)) = (name, sentence) else {
        return Err(form.refuse());
    };
    let mut db = app.database.begin().await?;
    sqlx::query("update installation set public_name = $1, sentence = $2, sign_in_layout = $3")
        .bind(name)
        .bind(sentence)
        .bind(input.layout)
        .execute(&mut *db)
        .await?;
    let user = Some(current.user);
    audit::record(&mut db, &client, Action::SignInPageChanged, user, None).await?;
    db.commit().await?;
    sign_in_page(State(app)).await
}

/// Returns false when the installation already has its owner.
pub async fn save_setup_code(database: &PgPool, hash: [u8; 32]) -> Result<bool, Error> {
    let saved = sqlx::query(
        "update installation set setup_code_hash = $1, setup_code_ends_at = now() + interval '1 hour'
         where setup_done_at is null",
    )
    .bind(hash.as_slice())
    .execute(database)
    .await?;
    Ok(saved.rows_affected() == 1)
}

/// `None` when another setup was faster.
pub async fn setup_code_is_right(database: &PgPool, hash: [u8; 32]) -> Result<Option<bool>, Error> {
    let right = sqlx::query_scalar(
        "select coalesce(setup_code_hash = $1 and setup_code_ends_at > now(), false) from installation where setup_done_at is null",
    );
    Ok(right.bind(hash.as_slice()).fetch_optional(database).await?)
}

/// Uses up the code. The row lock makes a second setup at the same moment wait, and then find it closed.
pub async fn finish_setup(db: &mut PgConnection, hash: [u8; 32]) -> Result<bool, Error> {
    let done = sqlx::query(
        "update installation set setup_done_at = now(), setup_code_hash = null, setup_code_ends_at = null
         where setup_done_at is null and setup_code_hash = $1 and setup_code_ends_at > now()",
    )
    .bind(hash.as_slice())
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}
