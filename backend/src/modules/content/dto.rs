use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use super::{
    convert::Earlier,
    document::Problem,
    drafts::DraftNote,
    plans::{Plan, PlannedAction},
    reviews::{Decision, Review},
    settings::Settings,
    shape::Shape,
};
use crate::modules::{
    projects::ids::{EntryId, FieldId, TypeId},
    websites::dto::EnvironmentKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum TypeKind {
    /// Many entries, such as articles.
    Collection,
    /// One entry, such as the settings of a website.
    Single,
    /// A part that other types use.
    Component,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
pub struct Field {
    pub id: FieldId,
    /// The name in the API. A draft can change it.
    #[schema(example = "headline")]
    pub key: String,
    /// The name of its value inside stored documents. `stored::TypeCopy` keeps it, and no answer shows it.
    #[serde(skip)]
    pub slot: String,
    /// Where its values were before its kind changed, the newest first.
    #[serde(skip)]
    pub earlier: Vec<Earlier>,
    /// The name that editors see.
    #[schema(example = "Headline")]
    pub name: String,
    /// One sentence for editors, below the field.
    pub help: String,
    pub shape: Shape,
    /// An entry can be saved without it, but not published.
    pub required: bool,
    /// Each language has its own value. Otherwise the value of the main language counts for all.
    pub localized: bool,
    #[serde(default)]
    pub settings: Settings,
    /// Hidden from editors and websites since then. Its values are kept.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub retired_at: Option<OffsetDateTime>,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
pub struct ContentType {
    pub id: TypeId,
    pub kind: TypeKind,
    /// The name in the API. It never changes.
    #[schema(example = "article")]
    pub key: String,
    #[schema(example = "Article")]
    pub name: String,
    /// The name for several entries, above their list.
    #[serde(default)]
    #[schema(example = "Articles")]
    pub plural: Option<String>,
    pub description: String,
    /// Where an entry stands on the website, for looking at drafts.
    #[schema(example = "/articles/{slug}")]
    pub preview_path: Option<String>,
    /// Someone else has to approve a version before it goes to production.
    pub needs_review: bool,
    /// In the order that editors see.
    pub fields: Vec<Field>,
    /// How many entries it has, without deleted ones.
    #[serde(default)]
    pub entries: i64,
    /// The number of its newest version. 0 before the first field, and for a copy from before versions existed.
    #[serde(default)]
    pub version: i32,
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub changed_at: Option<OffsetDateTime>,
    /// It takes no new entries since then. Websites keep those it has.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub archived_at: Option<OffsetDateTime>,
}

impl ContentType {
    /// The address of the main language counts for all. Translations then store none.
    /// A retired field still decides, because websites may still get what it held.
    pub fn shares_address(&self) -> bool {
        let addresses = self.fields.iter();
        let addresses = addresses.filter(|field| matches!(field.shape, Shape::Slug {}));
        addresses
            .max_by_key(|field| (field.active(), field.retired_at))
            .is_some_and(|field| !field.localized)
    }
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct TypesQuery {
    /// The types as websites of this environment get them. Without it, the newest ones, which you can change.
    pub environment: Option<EnvironmentKind>,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct SchemaQuery {
    /// The type as websites of this environment get it. Without it, the newest one.
    pub environment: Option<EnvironmentKind>,
    /// The draft instead, for whoever may change types. Not together with an environment.
    #[serde(default)]
    pub draft: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ContentTypes {
    pub types: Vec<ContentType>,
    /// Drafts that somebody works on. Only for those who may change types, and not for an environment.
    pub drafts: Vec<DraftNote>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddType {
    pub kind: TypeKind,
    /// Small letters, digits and `_`, starting with a letter.
    #[schema(example = "article")]
    pub key: String,
    #[schema(example = "Article")]
    pub name: String,
    /// The name for several entries, above their list.
    #[serde(default)]
    #[schema(example = "Articles")]
    pub plural: Option<String>,
    #[serde(default)]
    pub description: String,
    /// Start a draft with the fields of this type. Its entries are not copied.
    #[serde(default)]
    pub copy_of: Option<TypeId>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeType {
    pub name: String,
    /// It stays as it is when this is missing, and goes when it is empty.
    #[serde(default)]
    pub plural: Option<String>,
    #[serde(default)]
    pub description: String,
    /// A path that can hold `{slug}`, `{id}` and `{language}`. Missing or empty turns the preview off.
    #[serde(default)]
    #[schema(example = "/articles/{slug}")]
    pub preview_path: Option<String>,
    /// Someone else has to approve a version before it goes to production.
    #[serde(default)]
    pub needs_review: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddField {
    #[schema(example = "headline")]
    pub key: String,
    #[schema(example = "Headline")]
    pub name: String,
    #[serde(default)]
    pub help: String,
    pub shape: Shape,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub localized: bool,
    #[serde(default)]
    pub settings: Settings,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeField {
    pub name: String,
    #[serde(default)]
    pub help: String,
    /// The kind must stay the same.
    pub shape: Shape,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub localized: bool,
    /// They stay as they are when this is missing.
    #[serde(default)]
    pub settings: Option<Settings>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Order {
    /// Every field of the type once, also the retired ones.
    pub fields: Vec<FieldId>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Language {
    #[schema(example = "en")]
    pub code: String,
    /// Holds the values that are the same in every language.
    pub main: bool,
    /// Entries written in it, also deleted ones.
    pub entries: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Languages {
    pub languages: Vec<Language>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddLanguage {
    /// Such as `en`, `de-CH` or `zh-Hant`.
    #[schema(example = "de")]
    pub code: String,
    /// Make it the main language. Possible only while the project has no entries.
    #[serde(default)]
    pub main: bool,
}

/// In all languages together. Compared with production, or with the environment that a list was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum EntryState {
    /// Not on the website.
    Draft,
    /// On the website, and a newer version or another language is not.
    Changed,
    /// The website shows the newest version.
    Live,
}

/// One language of an entry, as the websites of one environment get it.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Live {
    pub environment: EnvironmentKind,
    #[schema(example = "en")]
    pub language: String,
    /// The version it was made from.
    pub number: i32,
    /// A field of it was not released there. Publish it again after the release, and websites get that field too.
    pub left_out: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    /// Empty when a schedule did it.
    pub published_by: Option<String>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct EntryRow {
    pub id: EntryId,
    /// The key of its content type.
    #[sqlx(rename = "type")]
    pub r#type: String,
    /// Its first text field, in the main language. Empty when nothing is written there yet.
    pub title: Option<String>,
    pub languages: Vec<String>,
    pub state: EntryState,
    /// Somebody asked for a review of the newest version of a language.
    pub review_asked: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub changed_at: OffsetDateTime,
    pub changed_by: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub deleted_at: Option<OffsetDateTime>,
    /// When a deleted entry is erased for good.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub erase_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
pub struct Entries {
    pub entries: Vec<EntryRow>,
    pub more: bool,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct EntriesQuery {
    /// Keys of content types, with commas between them.
    #[serde(default, rename = "type")]
    pub types: Option<String>,
    /// Part of the title, in any language.
    #[serde(default)]
    pub q: Option<String>,
    /// Up to 200 IDs of entries, with commas between them.
    #[serde(default)]
    pub ids: Option<String>,
    #[serde(default)]
    pub state: Option<EntryState>,
    /// What `state` compares with. Production when it is missing. Staging and development also show what production shows.
    #[serde(default)]
    pub environment: Option<EnvironmentKind>,
    /// Only those that wait for a review.
    #[serde(default)]
    pub review_asked: bool,
    /// Deleted entries instead of the others.
    #[serde(default)]
    pub deleted: bool,
    /// The last entry of the page before.
    #[serde(default)]
    pub after: Option<uuid::Uuid>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct EntryLanguage {
    #[schema(example = "en")]
    pub language: String,
    /// The number of the newest version.
    pub number: i32,
    pub title: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub changed_at: OffsetDateTime,
    pub changed_by: Option<String>,
    /// You wrote this version, yourself or through an app of yours. Someone else has to approve it.
    pub yours: bool,
}

#[derive(Serialize, ToSchema)]
pub struct Entry {
    #[serde(flatten)]
    pub entry: EntryRow,
    pub versions: Vec<EntryLanguage>,
    /// What websites get now.
    pub live: Vec<Live>,
    /// Of the newest version of each language.
    pub reviews: Vec<Review>,
    /// What happens later, the next first.
    pub planned: Vec<Plan>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Publish {
    pub environment: EnvironmentKind,
    #[schema(example = "en")]
    pub language: String,
    /// The version that you looked at. A newer one is not published by accident.
    pub number: i32,
}

#[derive(Serialize, ToSchema)]
pub struct Published {
    pub entry: Entry,
    /// Entries that it points to and that are not live there. Websites get it without them.
    pub missing: Vec<EntryRow>,
    /// Names of fields that are filled in and not released to this environment. Websites get it without them.
    #[schema(example = json!(["Summary"]))]
    pub left_out: Vec<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Unpublish {
    pub environment: EnvironmentKind,
    /// The main language takes all others with it.
    #[schema(example = "en")]
    pub language: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AskReview {
    #[schema(example = "en")]
    pub language: String,
    /// The version that you looked at.
    pub number: i32,
    /// What the other person should know. Up to 1000 characters.
    #[serde(default)]
    pub note: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DecideReview {
    #[schema(example = "en")]
    pub language: String,
    /// The version that you looked at.
    pub number: i32,
    pub decision: Decision,
    /// Why. Up to 1000 characters.
    #[serde(default)]
    pub answer: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MakePlan {
    pub action: PlannedAction,
    pub environment: EnvironmentKind,
    #[schema(example = "en")]
    pub language: String,
    /// The version to publish. It must be the newest one now. Not for taking something offline.
    #[serde(default)]
    pub number: Option<i32>,
    /// Within one year.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct Plans {
    /// The next 200.
    pub plans: Vec<Plan>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartPreview {
    pub environment: EnvironmentKind,
    #[schema(example = "en")]
    pub language: String,
}

#[derive(Serialize, ToSchema)]
pub struct Preview {
    /// The page to open in a frame.
    #[schema(example = "https://www.example.com/articles/opening-hours")]
    pub url: String,
    /// Send the token to this origin and to no other.
    #[schema(example = "https://www.example.com")]
    pub origin: String,
    /// Reads this one draft, and otherwise what the environment shows.
    pub token: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct Document {
    pub language: String,
    /// The version. 0 when nothing is written in this language yet.
    pub number: i32,
    /// The version of the type that it was read with. Send it back when you save.
    pub type_version: i32,
    /// A text in it was written with the earlier editor. Saving stores it as blocks.
    pub earlier_texts: bool,
    /// The values by the keys of their fields.
    #[schema(value_type = Object)]
    pub document: Map<String, Value>,
    /// Values from before a field changed its kind that do not fit the new one. The field is empty in `document`,
    /// and saving without it keeps them.
    pub kept: Vec<KeptValue>,
}

#[derive(Debug, PartialEq, Serialize, ToSchema)]
pub struct KeptValue {
    /// Keys of fields and blocks with `/` between them.
    #[schema(example = "price")]
    pub path: String,
    /// The earlier value, where one line can show it.
    #[schema(example = "12.505")]
    pub value: Option<String>,
    #[schema(example = "too_many_places")]
    pub problem: &'static str,
    /// The rule that it breaks.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>, example = 2)]
    pub expected: Option<Value>,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct DocumentQuery {
    #[param(example = "en")]
    pub language: String,
    /// The newest version when it is missing.
    #[serde(default)]
    pub number: Option<i32>,
    /// Every rich text as blocks, also where websites still get the earlier form.
    #[serde(default)]
    pub blocks: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateEntry {
    /// The key of a content type.
    #[serde(rename = "type")]
    #[schema(example = "article")]
    pub r#type: String,
    /// The values in the main language.
    #[schema(value_type = Object)]
    pub document: Map<String, Value>,
    /// The version of the type that your form was made for. If the type has a newer one, nothing is saved.
    #[serde(default)]
    pub type_version: Option<i32>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveDocument {
    #[schema(example = "en")]
    pub language: String,
    /// The version that you changed. If someone saved a newer one, yours is refused instead of replacing it.
    pub number: i32,
    #[schema(value_type = Object)]
    pub document: Map<String, Value>,
    /// Answer with every rich text as blocks, also where websites still get the earlier form.
    #[serde(default)]
    pub blocks: bool,
    /// The version of the type that your form was made for. If the type has a newer one, nothing is saved.
    #[serde(default)]
    pub type_version: Option<i32>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckEntry {
    /// The key of a content type.
    #[serde(rename = "type")]
    #[schema(example = "article")]
    pub r#type: String,
    #[schema(example = "en")]
    pub language: String,
    #[schema(value_type = Object)]
    pub document: Map<String, Value>,
    /// Ask whether it could be published. Otherwise only whether it could be saved.
    #[serde(default)]
    pub publish: bool,
}

#[derive(Serialize, ToSchema)]
pub struct Problems {
    pub problems: Vec<Problem>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Version {
    pub number: i32,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub saved_at: OffsetDateTime,
    pub saved_by: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Versions {
    pub versions: Vec<Version>,
    pub more: bool,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct VersionsQuery {
    #[param(example = "en")]
    pub language: String,
    /// The last version of the page before.
    #[serde(default)]
    pub before: Option<i32>,
}
