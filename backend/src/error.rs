//! One error format for every answer: a code, a sentence and the request ID.
//! The reason behind an internal error goes to the log only.

use std::collections::BTreeMap;

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::modules::{content::document::Problem, usage::full::Full};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("The request is not valid.")]
    BadRequest,
    #[error("Nothing was found here.")]
    NotFound,
    #[error("This address does not accept that method.")]
    MethodNotAllowed,
    #[error("The request is too large.")]
    TooLarge,
    #[error("The request must be JSON.")]
    NotJson,
    /// Pairs of field name and problem. Empty when the body does not have the right shape at all.
    #[error("Some fields are not valid.")]
    InvalidFields(Vec<(&'static str, &'static str)>),
    #[error("Some values are not valid.")]
    InvalidContent(Vec<Problem>),
    #[error("Sign in first.")]
    NotSignedIn,
    /// The same for a wrong password, an unknown address, a suspended account and a pause.
    #[error("Email or password is incorrect.")]
    SignInFailed,
    /// The same for an unknown one, a wrong signature and a suspended account.
    #[error("This passkey does not open an account here.")]
    PasskeyRefused,
    #[error("This request did not come from the Studio, or the page was open for too long.")]
    CsrfFailed,
    #[error("This installation does not allow new accounts without an invitation.")]
    RegistrationClosed,
    #[error("This setup code is not right, or its hour is over.")]
    SetupCodeInvalid,
    #[error("Turn on two-step codes first.")]
    TwoStepRequired,
    #[error("Confirm that it is you first.")]
    StepUpRequired,
    #[error("This code is not right.")]
    CodeInvalid,
    /// The tries or the time are over, for a sign-in or for adding an app.
    #[error("This attempt is over. Start again.")]
    AttemptOver,
    #[error("Your role needs two-step codes, so they cannot be turned off.")]
    RequiredByRole,
    #[error("Your role in this project does not include this.")]
    PermissionDenied,
    #[error("The person who runs this server closed this project.")]
    ProjectSuspended,
    #[error("This project is archived, so nothing in it can change.")]
    ProjectArchived,
    #[error("This key does not work. It may be mistyped, ended or revoked.")]
    KeyInvalid,
    #[error(
        "Pages on this address may not read with this key. Verify the website in Rushwork first."
    )]
    OriginNotAllowed,
    #[error(
        "This is a secret key, and it came from a browser. Everyone who opens the page can copy it, so revoke it now."
    )]
    BrowserRefused,
    #[error("This key does not work from this address. Its networks are set in Rushwork.")]
    AddressNotAllowed,
    /// A code and a sentence for something that cannot be done as things are now.
    #[error("{1}")]
    Conflict(&'static str, &'static str),
    /// These files have to be copied to the other bucket first. Callers do that and try again, see `media::moves`.
    #[error("The files are still being copied to their new place. Try again in a moment.")]
    NeedsMove(Vec<uuid::Uuid>),
    #[error("{0}")]
    LimitReached(Full),
    #[error("This link was already used, or its time ran out.")]
    LinkInvalid,
    /// Holds the seconds to wait.
    #[error("Too many tries. Wait before the next one.")]
    TooMany(u64),
    #[error("Something went wrong on our side.")]
    Internal,
    #[error("The service is not available right now. Try again in a moment.")]
    Unavailable,
}

impl Error {
    pub const fn parts(&self) -> (StatusCode, &'static str) {
        match self {
            Self::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::MethodNotAllowed => (StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed"),
            Self::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
            Self::NotJson => (StatusCode::UNSUPPORTED_MEDIA_TYPE, "not_json"),
            Self::InvalidFields(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid_fields"),
            Self::InvalidContent(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid_content"),
            Self::NotSignedIn => (StatusCode::UNAUTHORIZED, "not_signed_in"),
            Self::SignInFailed => (StatusCode::UNAUTHORIZED, "sign_in_failed"),
            Self::PasskeyRefused => (StatusCode::UNAUTHORIZED, "passkey_refused"),
            Self::CsrfFailed => (StatusCode::FORBIDDEN, "csrf_failed"),
            Self::RegistrationClosed => (StatusCode::FORBIDDEN, "registration_closed"),
            Self::SetupCodeInvalid => (StatusCode::FORBIDDEN, "setup_code_invalid"),
            Self::TwoStepRequired => (StatusCode::FORBIDDEN, "two_step_required"),
            Self::StepUpRequired => (StatusCode::FORBIDDEN, "step_up_required"),
            Self::CodeInvalid => (StatusCode::UNPROCESSABLE_ENTITY, "code_invalid"),
            Self::AttemptOver => (StatusCode::GONE, "attempt_over"),
            Self::RequiredByRole => (StatusCode::CONFLICT, "required_by_role"),
            Self::PermissionDenied => (StatusCode::FORBIDDEN, "permission_denied"),
            Self::ProjectSuspended => (StatusCode::FORBIDDEN, "project_suspended"),
            Self::ProjectArchived => (StatusCode::CONFLICT, "project_archived"),
            Self::KeyInvalid => (StatusCode::UNAUTHORIZED, "key_invalid"),
            Self::OriginNotAllowed => (StatusCode::FORBIDDEN, "origin_not_allowed"),
            Self::BrowserRefused => (StatusCode::FORBIDDEN, "browser_refused"),
            Self::AddressNotAllowed => (StatusCode::FORBIDDEN, "address_not_allowed"),
            Self::Conflict(code, _) => (StatusCode::CONFLICT, code),
            Self::NeedsMove(_) => (StatusCode::CONFLICT, "files_not_ready"),
            Self::LimitReached(_) => (StatusCode::CONFLICT, "limit_reached"),
            Self::LinkInvalid => (StatusCode::GONE, "link_invalid"),
            Self::TooMany(_) => (StatusCode::TOO_MANY_REQUESTS, "too_many"),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
        }
    }

    /// Gives errors made by a library, such as a refused body, the same format as our own.
    pub fn from_status(status: StatusCode) -> Self {
        match status {
            StatusCode::NOT_FOUND => Self::NotFound,
            StatusCode::METHOD_NOT_ALLOWED => Self::MethodNotAllowed,
            StatusCode::PAYLOAD_TOO_LARGE => Self::TooLarge,
            StatusCode::UNSUPPORTED_MEDIA_TYPE => Self::NotJson,
            StatusCode::UNPROCESSABLE_ENTITY => Self::InvalidFields(Vec::new()),
            StatusCode::SERVICE_UNAVAILABLE => Self::Unavailable,
            status if status.is_client_error() => Self::BadRequest,
            _ => Self::Internal,
        }
    }
}

/// The body is written in `middleware::observe`, which knows the request ID.
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let mut response = self.parts().0.into_response();
        response.extensions_mut().insert(self);
        response
    }
}

impl From<crate::storage::Refusal> for Error {
    fn from(refusal: crate::storage::Refusal) -> Self {
        tracing::error!(%refusal, "Storage error");
        Self::Unavailable
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(%error, "Database error");
        match error {
            sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed | sqlx::Error::Io(_) => {
                Self::Unavailable
            }
            // Out of connections, or stopping and starting.
            sqlx::Error::Database(problem)
                if problem
                    .code()
                    .is_some_and(|code| code.starts_with("53") || code.starts_with("57P")) =>
            {
                Self::Unavailable
            }
            _ => Self::Internal,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetails,
}

#[derive(Serialize, ToSchema)]
pub struct ErrorDetails {
    /// Stays the same between versions, for use in code.
    #[schema(example = "not_found")]
    pub code: &'static str,
    /// For people. Can change.
    pub message: String,
    pub request_id: String,
    /// One problem per field, such as `"password": "too_short"`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<&'static str, &'static str>,
    /// The problems of a document, with the place of each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Problem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
}
