pub mod connected;
pub mod devices;
pub mod passkeys;
pub mod two_step;

use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{HeaderMap, StatusCode, request::Parts},
};

use super::{
    application::{
        accounts, email, password,
        sign_in::{self, Answer, Before, SignedIn},
    },
    domain::ids::{SessionId, UserId},
    dto::{
        Accepted, Account, ChangeEmail, ChangePassword, ChangeProfile, CodeNeeded, CsrfToken,
        EmailOnly, Person, Register, Setup, SignIn, SignInAnswer, TokenAndPassword, TokenOnly,
    },
    infrastructure::{accounts as store, sessions},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::{
        client::Client,
        cookies, csrf,
        limiter::{DAY, HOUR, MINUTE},
    },
    modules::installation,
    workers::outbox,
};

/// Browsers keep a cookie for 400 days at most.
const DEVICE_SECONDS: i64 = 400 * 24 * 60 * 60;

const CHALLENGE_SECONDS: i64 = 5 * 60;

/// The person behind a request. A handler that takes it cannot be reached without a live session,
/// nor by somebody who still has to turn on two-step codes.
pub struct Current {
    pub session: SessionId,
    pub user: UserId,
    security_version: i32,
    /// Two-step codes are on.
    pub two_step: bool,
    limited: bool,
    /// The password, and the code where there is one, were checked in the last 10 minutes.
    fresh: bool,
}

impl Current {
    /// A program with a token. It has no password to check again, so everything that asks for that refuses it.
    pub const fn program(id: uuid::Uuid) -> Self {
        Self {
            session: SessionId(uuid::Uuid::nil()),
            user: UserId(id),
            security_version: 0,
            two_step: true,
            limited: false,
            fresh: false,
        }
    }

    pub const fn is_program(&self) -> bool {
        self.session.0.is_nil()
    }

    /// The person who was signed in when we gave something out, if that session still lasts.
    pub(crate) async fn again(app: &App, session: SessionId) -> Result<Option<Self>, Error> {
        let everyone = app.settings.two_step_for_everyone;
        let live = sessions::still(&app.database, session, everyone).await?;
        Ok(live.map(Self::from).filter(|current| !current.limited))
    }

    /// For every change that decides who can sign in.
    pub fn checked(&self) -> Result<(), Error> {
        self.fresh.then_some(()).ok_or(Error::StepUpRequired)
    }

    /// For a form that asks for the password itself, so only an old check of the code is missing.
    fn code_checked(&self) -> Result<(), Error> {
        if self.two_step {
            self.checked()
        } else {
            Ok(())
        }
    }
}

impl From<sessions::Live> for Current {
    fn from(live: sessions::Live) -> Self {
        Self {
            session: live.id,
            user: live.user_id,
            security_version: live.security_version,
            two_step: live.two_step,
            limited: live.limited,
            fresh: live.fresh,
        }
    }
}

impl FromRequestParts<App> for Current {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let AnySession(current) = AnySession::from_request_parts(parts, app).await?;
        if current.limited {
            return Err(Error::TwoStepRequired);
        }
        Ok(current)
    }
}

/// Also lets in somebody who must turn on two-step codes first. Only for what they need to do that.
pub struct AnySession(pub Current);

impl FromRequestParts<App> for AnySession {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let token = cookies::read(&parts.headers, cookies::SESSION).ok_or(Error::NotSignedIn)?;
        let live = sessions::find(&app.database, &token, app.settings.two_step_for_everyone)
            .await?
            .ok_or(Error::NotSignedIn)?;
        if live.touch {
            sessions::touch(&app.database, live.id, app.settings.session_idle_minutes).await?;
        }
        Ok(Self(live.into()))
    }
}

fn before(headers: &HeaderMap) -> Before {
    Before {
        session: cookies::read(headers, cookies::SESSION),
        device: cookies::read(headers, cookies::DEVICE),
    }
}

fn session_cookie(
    app: &App,
    headers: &mut HeaderMap,
    token: &super::domain::token::Token,
) -> Result<(), Error> {
    cookies::set(
        headers,
        cookies::SESSION,
        token,
        i64::from(app.settings.session_total_hours) * 60 * 60,
    )
}

pub fn welcome_cookies(app: &App, signed_in: &SignedIn) -> Result<HeaderMap, Error> {
    let mut headers = HeaderMap::new();
    session_cookie(app, &mut headers, &signed_in.session)?;
    if let Some(device) = &signed_in.device {
        cookies::set(&mut headers, cookies::DEVICE, device, DEVICE_SECONDS)?;
    }
    Ok(headers)
}

fn welcome(app: &App, signed_in: SignedIn) -> Result<(HeaderMap, Json<Person>), Error> {
    Ok((welcome_cookies(app, &signed_in)?, Json(signed_in.person)))
}

async fn accepted(app: &App) -> Result<(StatusCode, Json<Accepted>), Error> {
    let mail_is_slow = outbox::is_slow(&app.database).await?;
    Ok((StatusCode::ACCEPTED, Json(Accepted { mail_is_slow })))
}

/// Whether first setup is still open.
#[utoipa::path(get, path = "/api/v1/setup", tag = "Setup", responses(
    (status = 204, description = "Open"),
    (status = 404, description = "An owner exists, so setup is closed for good", body = ErrorBody)
))]
pub async fn setup_state(State(app): State<App>, client: Client) -> Result<StatusCode, Error> {
    app.limit_network("setup-page", &client, 30, MINUTE).await?;
    if installation::read(&app.database).await?.set_up {
        return Err(Error::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Create the first owner, with the code from `rushwork setup-code`.
#[utoipa::path(post, path = "/api/v1/setup", tag = "Setup", request_body = Setup, responses(
    (status = 201, description = "Signed in as the owner", body = Person),
    (status = 403, description = "`setup_code_invalid`", body = ErrorBody),
    (status = 404, body = ErrorBody, description = "Closed"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn setup(
    State(app): State<App>,
    client: Client,
    Json(input): Json<Setup>,
) -> Result<(StatusCode, HeaderMap, Json<Person>), Error> {
    app.limit_network("setup", &client, 10, HOUR).await?;
    let (headers, person) = welcome(&app, accounts::set_up(&app, &client, input).await?)?;
    Ok((StatusCode::CREATED, headers, person))
}

/// The token every write needs.
#[utoipa::path(get, path = "/api/v1/auth/csrf", tag = "Session", responses((status = 200, body = CsrfToken)))]
pub async fn csrf_token(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
) -> Result<(HeaderMap, Json<CsrfToken>), Error> {
    app.limit_network("csrf", &client, 60, MINUTE).await?;
    let (token, visitor) = csrf::issue(&app, &headers)?;
    let mut answer = HeaderMap::new();
    if let Some(visitor) = visitor {
        cookies::set(&mut answer, cookies::VISITOR, &visitor, 24 * 60 * 60)?;
    }
    Ok((
        answer,
        Json(CsrfToken {
            token: token.text(),
        }),
    ))
}

/// Who is signed in.
#[utoipa::path(get, path = "/api/v1/auth/session", tag = "Session", responses(
    (status = 200, body = Person),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn session(
    State(app): State<App>,
    AnySession(current): AnySession,
) -> Result<Json<Person>, Error> {
    let mut db = app.database.acquire().await?;
    Ok(Json(
        store::person(&mut db, current.user, app.settings.two_step_for_everyone).await?,
    ))
}

/// Sign in.
#[utoipa::path(post, path = "/api/v1/auth/login", tag = "Session", request_body = SignIn, responses(
    (status = 200, body = SignInAnswer, description = "The person, or `code_needed`"),
    (status = 401, body = ErrorBody, description = "`sign_in_failed`, for every reason alike"),
    (status = 429, body = ErrorBody, description = "`too_many`, counted for the network")
))]
pub async fn login(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
    Json(input): Json<SignIn>,
) -> Result<(HeaderMap, Json<SignInAnswer>), Error> {
    app.limit_network("login", &client, 30, 5 * MINUTE).await?;
    match sign_in::sign_in(&app, &client, before(&headers), input).await? {
        Answer::SignedIn(signed_in) => {
            let (answer, Json(person)) = welcome(&app, *signed_in)?;
            Ok((answer, Json(SignInAnswer::SignedIn(person))))
        }
        Answer::CodeNeeded(challenge) => {
            let mut answer = HeaderMap::new();
            cookies::set(
                &mut answer,
                cookies::CHALLENGE,
                &challenge,
                CHALLENGE_SECONDS,
            )?;
            let needed = CodeNeeded { code_needed: true };
            Ok((answer, Json(SignInAnswer::CodeNeeded(needed))))
        }
    }
}

/// Sign out here. Works without a session too.
#[utoipa::path(post, path = "/api/v1/auth/logout", tag = "Session", responses((status = 204, description = "Signed out")))]
pub async fn logout(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
) -> Result<(StatusCode, HeaderMap), Error> {
    sign_in::sign_out(&app, &client, cookies::read(&headers, cookies::SESSION)).await?;
    let mut answer = HeaderMap::new();
    cookies::clear(&mut answer, cookies::SESSION)?;
    Ok((StatusCode::NO_CONTENT, answer))
}

/// Ask for an account.
#[utoipa::path(post, path = "/api/v1/auth/register", tag = "Account", request_body = Register, responses(
    (status = 202, description = "The same for every address", body = Accepted),
    (status = 403, body = ErrorBody, description = "`registration_closed`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn register(
    State(app): State<App>,
    client: Client,
    Json(input): Json<Register>,
) -> Result<(StatusCode, Json<Accepted>), Error> {
    app.limit_network("register", &client, 5, HOUR).await?;
    accounts::register(&app, input).await?;
    accepted(&app).await
}

/// Send the confirmation again. The older link stops working.
#[utoipa::path(post, path = "/api/v1/auth/email/resend-verification", tag = "Account", request_body = EmailOnly, responses(
    (status = 202, description = "The same for every address", body = Accepted),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn resend_confirmation(
    State(app): State<App>,
    client: Client,
    Json(input): Json<EmailOnly>,
) -> Result<(StatusCode, Json<Accepted>), Error> {
    app.limit_network("resend", &client, 10, HOUR).await?;
    accounts::resend_confirmation(&app, &input.email).await?;
    accepted(&app).await
}

/// Confirm an address with the link and the password chosen before.
#[utoipa::path(post, path = "/api/v1/auth/email/verify", tag = "Account", request_body = TokenAndPassword, responses(
    (status = 204, description = "Confirmed"),
    (status = 401, body = ErrorBody, description = "`sign_in_failed`: wrong password"),
    (status = 410, body = ErrorBody, description = "`link_invalid`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn confirm_email(
    State(app): State<App>,
    client: Client,
    Json(input): Json<TokenAndPassword>,
) -> Result<StatusCode, Error> {
    app.limit_network("confirm", &client, 30, HOUR).await?;
    accounts::confirm(&app, &client, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Ask for a link to choose a new password.
#[utoipa::path(post, path = "/api/v1/auth/password/forgot", tag = "Password", request_body = EmailOnly, responses(
    (status = 202, description = "The same for every address", body = Accepted),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn forgot_password(
    State(app): State<App>,
    client: Client,
    Json(input): Json<EmailOnly>,
) -> Result<(StatusCode, Json<Accepted>), Error> {
    app.limit_network("forgot", &client, 10, HOUR).await?;
    password::forgot(&app, &client, &input.email).await?;
    accepted(&app).await
}

/// Choose a new password with a link. Signs out every device and signs nobody in.
#[utoipa::path(post, path = "/api/v1/auth/password/reset", tag = "Password", request_body = TokenAndPassword, responses(
    (status = 204, description = "Changed"),
    (status = 410, body = ErrorBody, description = "`link_invalid`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. The link still works"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn reset_password(
    State(app): State<App>,
    client: Client,
    Json(input): Json<TokenAndPassword>,
) -> Result<(StatusCode, HeaderMap), Error> {
    app.limit_network("reset", &client, 10, HOUR).await?;
    password::reset(&app, &client, input).await?;
    let mut answer = HeaderMap::new();
    cookies::clear(&mut answer, cookies::SESSION)?;
    Ok((StatusCode::NO_CONTENT, answer))
}

/// Change your password. Other devices are signed out.
#[utoipa::path(post, path = "/api/v1/auth/password/change", tag = "Password", request_body = ChangePassword, responses(
    (status = 204, description = "Changed. The session cookie has a new value"),
    (status = 401, body = ErrorBody, description = "`sign_in_failed`: wrong current password"),
    (status = 403, body = ErrorBody, description = "`step_up_required`: two-step codes are on and the last check is over 10 minutes old"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn change_password(
    State(app): State<App>,
    client: Client,
    current: Current,
    Json(input): Json<ChangePassword>,
) -> Result<(StatusCode, HeaderMap), Error> {
    current.code_checked()?;
    app.limit("password", &current.user.0.to_string(), 5, HOUR)
        .await?;
    let token = password::change(&app, &client, current.user, current.session, input).await?;
    let mut answer = HeaderMap::new();
    session_cookie(&app, &mut answer, &token)?;
    Ok((StatusCode::NO_CONTENT, answer))
}

/// Ask to use another address. Nothing changes until its link is opened.
#[utoipa::path(post, path = "/api/v1/auth/email/change", tag = "Email", request_body = ChangeEmail, responses(
    (status = 202, description = "The same if the address already has an account", body = Accepted),
    (status = 401, body = ErrorBody, description = "`sign_in_failed`: wrong current password"),
    (status = 403, body = ErrorBody, description = "`step_up_required`: two-step codes are on and the last check is over 10 minutes old"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn change_email(
    State(app): State<App>,
    client: Client,
    current: Current,
    Json(input): Json<ChangeEmail>,
) -> Result<(StatusCode, Json<Accepted>), Error> {
    current.code_checked()?;
    app.limit("password", &current.user.0.to_string(), 5, HOUR)
        .await?;
    email::ask(&app, &client, current.user, input).await?;
    accepted(&app).await
}

/// Finish the change with the link from the new address, while signed in.
#[utoipa::path(post, path = "/api/v1/auth/email/change/confirm", tag = "Email", request_body = TokenOnly, responses(
    (status = 204, description = "Changed. The session cookie has a new value"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 410, body = ErrorBody, description = "`link_invalid`")
))]
pub async fn confirm_new_email(
    State(app): State<App>,
    client: Client,
    current: Current,
    Json(input): Json<TokenOnly>,
) -> Result<(StatusCode, HeaderMap), Error> {
    app.limit("change-confirm", &current.user.0.to_string(), 10, HOUR)
        .await?;
    let token = email::confirm(&app, &client, current.user, current.session, &input.token).await?;
    let mut answer = HeaderMap::new();
    session_cookie(&app, &mut answer, &token)?;
    Ok((StatusCode::NO_CONTENT, answer))
}

/// Stop a waiting change with the link from the warning.
#[utoipa::path(post, path = "/api/v1/auth/email/change/stop", tag = "Email", request_body = TokenOnly, responses(
    (status = 204, description = "Stopped"),
    (status = 410, body = ErrorBody, description = "`link_invalid`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn stop_email_change_by_link(
    State(app): State<App>,
    client: Client,
    Json(input): Json<TokenOnly>,
) -> Result<StatusCode, Error> {
    app.limit_network("change-stop", &client, 10, HOUR).await?;
    email::stop_by_link(&app, &client, &input.token).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Stop your own waiting change.
#[utoipa::path(delete, path = "/api/v1/auth/email/change", tag = "Email", responses(
    (status = 204, description = "Nothing is waiting any more"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn stop_email_change(
    State(app): State<App>,
    client: Client,
    current: Current,
) -> Result<StatusCode, Error> {
    email::stop(&app, &client, current.user).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Your own account.
#[utoipa::path(get, path = "/api/v1/account/profile", tag = "Account", responses(
    (status = 200, body = Account),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn profile(State(app): State<App>, current: Current) -> Result<Json<Account>, Error> {
    Ok(Json(store::read(&app.database, current.user).await?))
}

/// Change your name.
#[utoipa::path(patch, path = "/api/v1/account/profile", tag = "Account", request_body = ChangeProfile, responses(
    (status = 200, body = Account),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change_profile(
    State(app): State<App>,
    client: Client,
    current: Current,
    Json(input): Json<ChangeProfile>,
) -> Result<Json<Account>, Error> {
    app.limit("rename", &current.user.0.to_string(), 30, DAY)
        .await?;
    accounts::rename(&app, &client, current.user, &input.name).await?;
    profile(State(app), current).await
}
