use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{
    IntoParams, PartialSchema, ToSchema,
    openapi::{ObjectBuilder, RefOr, Schema, Type},
};
use uuid::Uuid;

use crate::modules::{
    projects::ids::{MessageId, WebhookId},
    websites::dto::EnvironmentKind,
};

macro_rules! events {
    ($($name:ident = $word:literal,)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum Event {
            $(#[serde(rename = $word)] $name,)+
        }

        // The derive cannot read a word that a macro passes on, and would describe the names of this file instead.
        impl PartialSchema for Event {
            fn schema() -> RefOr<Schema> {
                let words = Self::ALL.iter().map(|one| one.name());
                ObjectBuilder::new().schema_type(Type::String).enum_values(Some(words)).into()
            }
        }
        impl ToSchema for Event {}

        impl Event {
            pub const ALL: &[Self] = &[$(Self::$name),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => $word,)+ }
            }
        }
    };
}

events! {
    EntryCreated = "entry.created",
    EntrySaved = "entry.saved",
    EntryDeleted = "entry.deleted",
    EntryRestored = "entry.restored",
    EntryPublished = "entry.published",
    EntryUnpublished = "entry.unpublished",
    ReviewAsked = "review.asked",
    ReviewDecided = "review.decided",
}

/// What a test sends. Nobody can choose it.
pub const TEST: &str = "webhook.test";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Off {
    /// Somebody switched it off.
    Person,
    /// The other side answered 410, which means that it wants no more messages.
    Gone,
    /// One message failed for 7 hours, and nothing else got through in that time.
    Failing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum MessageState {
    Waiting,
    Delivered,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Trouble {
    /// The hostname has no address.
    NoAddress,
    /// It leads into a private network.
    Forbidden,
    /// Nothing answered within 10 seconds, or the certificate is wrong.
    NoAnswer,
    /// It answered with another status than 2xx.
    Refused,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Webhook {
    pub id: WebhookId,
    #[schema(example = "Rebuild the website")]
    pub name: String,
    #[schema(example = "https://www.example.com/api/rushwork")]
    pub url: String,
    pub environment: EnvironmentKind,
    /// Names of events.
    pub events: Vec<String>,
    /// Why it sends nothing. Empty while it is on.
    pub off: Option<Off>,
    /// When a message last got through.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub worked_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    pub created_by: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Webhooks {
    pub webhooks: Vec<Webhook>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveWebhook {
    #[schema(example = "Rebuild the website")]
    pub name: String,
    /// `https://`, without a user name in it.
    #[schema(example = "https://www.example.com/api/rushwork")]
    pub url: String,
    /// Which places on the web it hears about when something is published. Staging and development also
    /// hear about production, because they show the same.
    pub environment: EnvironmentKind,
    pub events: BTreeSet<Event>,
    #[serde(default = "on")]
    pub on: bool,
}

const fn on() -> bool {
    true
}

#[derive(Serialize, ToSchema)]
pub struct NewSecret {
    pub webhook: Webhook,
    /// Shown only now. Your program checks the signature of each message with it.
    #[schema(example = "whsec_C2FVsBQIhrscChlQIMV+b5sSYspob7oD5J8YqGqyk0c=")]
    pub secret: String,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Message {
    pub id: MessageId,
    #[schema(example = "entry.published")]
    pub event: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    pub state: MessageState,
    pub tries: i32,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub tried_at: Option<OffsetDateTime>,
    /// The HTTP status of the last answer.
    pub status: Option<i32>,
    pub problem: Option<Trouble>,
    /// What was sent.
    pub body: String,
}

#[derive(Serialize, ToSchema)]
pub struct Messages {
    pub messages: Vec<Message>,
    pub more: bool,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct MessagesQuery {
    /// The last message of the page before.
    #[serde(default)]
    pub before: Option<Uuid>,
}
