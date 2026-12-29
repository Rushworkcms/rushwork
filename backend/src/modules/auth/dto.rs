//! Request types refuse unknown fields, so nobody can set something that the form does not show.

use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use webauthn_rs_proto::{PublicKeyCredential, RegisterPublicKeyCredential};

use super::domain::{
    ids::{ConnectedId, PasskeyId, SessionId, UserId},
    provider::Provider,
};

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    #[schema(value_type = String, example = "XXXXX-XXXXX-XXXXX-XXXXX")]
    pub setup_code: SecretString,
    pub name: String,
    pub email: String,
    #[schema(value_type = String, format = Password)]
    pub password: SecretString,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub name: String,
    pub email: String,
    #[schema(value_type = String, format = Password)]
    pub password: SecretString,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SignIn {
    pub email: String,
    #[schema(value_type = String, format = Password)]
    pub password: SecretString,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EmailOnly {
    pub email: String,
}

/// The token is the part of the link after the # sign.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenOnly {
    #[schema(value_type = String)]
    pub token: SecretString,
}

/// The token is the part of the link after the # sign.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenAndPassword {
    #[schema(value_type = String)]
    pub token: SecretString,
    #[schema(value_type = String, format = Password)]
    pub password: SecretString,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    #[schema(value_type = String, format = Password)]
    pub current_password: SecretString,
    #[schema(value_type = String, format = Password)]
    pub new_password: SecretString,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeEmail {
    pub new_email: String,
    #[schema(value_type = String, format = Password)]
    pub current_password: SecretString,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeProfile {
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct CsrfToken {
    /// Send it back in the `x-csrf-token` header of every write. It changes when the session changes.
    pub token: String,
}

/// The same for every address, whether it has an account or not.
#[derive(Serialize, ToSchema)]
pub struct Accepted {
    /// Emails from this installation are late right now, for everyone.
    pub mail_is_slow: bool,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Person {
    pub id: UserId,
    pub name: String,
    pub email: String,
    pub email_confirmed: bool,
    pub installation_owner: bool,
    /// This person must turn on two-step codes first. Until then every other address answers `two_step_required`.
    pub two_step_missing: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(untagged)]
pub enum SignInAnswer {
    SignedIn(Person),
    CodeNeeded(CodeNeeded),
}

/// The password was right. Send a two-step code or a recovery code within 5 minutes.
#[derive(Serialize, ToSchema)]
pub struct CodeNeeded {
    #[schema(example = true)]
    pub code_needed: bool,
}

/// 6 digits from the app, or a recovery code where that is what the address asks for.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CodeOnly {
    #[schema(value_type = String)]
    pub code: SecretString,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckAgain {
    #[schema(value_type = String, format = Password)]
    pub password: SecretString,
    /// Needed when two-step codes are on. 6 digits, or a recovery code.
    #[schema(value_type = Option<String>)]
    pub code: Option<SecretString>,
}

/// Shown once. Asking again makes a new secret.
#[derive(Serialize, ToSchema)]
pub struct NewApp {
    /// For typing by hand.
    #[schema(example = "XXXX XXXX XXXX XXXX XXXX XXXX XXXX XXXX")]
    pub key: String,
    /// The QR code as one SVG path, for a drawing of `picture_size` by `picture_size`.
    pub picture: String,
    pub picture_size: i32,
}

/// Shown once. Only hashes are stored.
#[derive(Serialize, ToSchema)]
pub struct RecoveryCodes {
    #[schema(example = json!(["XXXX-XXXX-XXXX-XXXX-XXXX-XXXX"]))]
    pub recovery_codes: Vec<String>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct TwoStep {
    /// Then they cannot be turned off.
    pub required: bool,
    /// Empty while two-step codes are off.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub added_at: Option<OffsetDateTime>,
    pub recovery_codes_left: i64,
}

/// What the browser hands to the device, as in the JSON form of WebAuthn.
#[derive(Serialize, ToSchema)]
pub struct PasskeyQuestion {
    #[schema(value_type = Object)]
    pub options: serde_json::Value,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UsePasskey {
    /// What `toJSON()` of the credential gives.
    #[schema(value_type = Object)]
    pub credential: PublicKeyCredential,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddPasskey {
    /// Up to 80 characters, so that you know it again in the list.
    pub name: String,
    /// What `toJSON()` of the credential gives.
    #[schema(value_type = Object)]
    pub credential: RegisterPublicKeyCredential,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PasskeyShown {
    pub id: PasskeyId,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub added_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Leave {
    /// The page of the Studio to open after the sign-in.
    #[schema(example = "/projects")]
    pub next: String,
}

#[derive(Serialize, ToSchema)]
pub struct PageToOpen {
    /// A page of the provider. Open it in this browser within 10 minutes.
    pub address: String,
}

/// An account at a provider that opens this one.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Connected {
    pub id: ConnectedId,
    pub provider: Provider,
    /// The address or the name there, as it was when it was connected.
    #[schema(example = "you@example.com")]
    pub label: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub added_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
pub struct Security {
    pub two_step: TwoStep,
    pub passkeys: Vec<PasskeyShown>,
    /// False when the address of the installation has no name, such as `http://127.0.0.1:3000`.
    pub passkeys_possible: bool,
    pub connected_accounts: Vec<Connected>,
    /// The ones this server uses.
    pub providers: Vec<Provider>,
    pub devices: i64,
    /// The newest refused sign-in of the last 7 days.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub refused_at: Option<OffsetDateTime>,
    /// The password, and the code where there is one, were checked in the last 10 minutes.
    pub checked: bool,
}

/// One place where the account is signed in.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Device {
    pub id: SessionId,
    #[schema(example = "Firefox on Linux")]
    pub name: String,
    pub address: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub signed_in_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub last_seen_at: OffsetDateTime,
    /// The one that asks.
    pub current: bool,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Account {
    pub name: String,
    pub email: String,
    pub email_confirmed: bool,
    /// Waiting until its owner opens the link we sent there.
    pub new_email: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub password_changed_at: OffsetDateTime,
}
