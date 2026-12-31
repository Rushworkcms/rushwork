use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    auth::domain::ids::UserId,
    media::dto::MediaEvent,
    projects::{
        access::ProjectDb,
        ids::{MediaId, ProjectId},
    },
    websites::dto::EnvironmentKind::{self, Development, Production, Staging},
};
use crate::{error::Error, middleware::client::Client};

/// Fixed words, so no secret or typed text can end up in the log.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    InstallationSetUp,
    AccountCreated,
    AccountRenamed,
    SignedIn,
    SignedInWithCode,
    SignedInWithRecoveryCode,
    SignedInWithPasskey,
    SignedInWithConnectedAccount,
    SignInRefused,
    CodeRefused,
    SignedOut,
    DeviceSignedOut,
    OtherDevicesSignedOut,
    CheckedAgain,
    CheckRefused,
    TwoStepTurnedOn,
    TwoStepAppReplaced,
    TwoStepTurnedOff,
    TwoStepReset,
    AccountSuspended,
    AccountOpened,
    SignedOutOnServer,
    RecoveryCodesRenewed,
    PasskeyAdded,
    PasskeyRemoved,
    AccountConnected,
    AccountDisconnected,
    PasswordChanged,
    PasswordReset,
    PasswordResetRequested,
    EmailConfirmed,
    EmailChangeRequested,
    EmailChangeStopped,
    EmailChanged,
    ProjectCreated,
    ProjectRenamed,
    ProjectDescribed,
    WebsiteDefaultsChanged,
    ContentDefaultsChanged,
    ProjectArchived,
    ProjectReopened,
    ProjectSuspended,
    ProjectOpened,
    ProjectLimitsChanged,
    ProjectDeleted,
    ProjectRestored,
    ProjectErased,
    MemberInvited,
    MemberJoined,
    MemberLeft,
    MemberRemoved,
    MemberRoleChanged,
    InvitationCancelled,
    InvitationDeclined,
    RoleCreated,
    RoleChanged,
    RoleDeleted,
    EnvironmentAdded,
    EnvironmentChanged,
    EnvironmentArchived,
    EnvironmentReopened,
    WebsiteAdded,
    WebsiteVerified,
    WebsiteRecordMissing,
    WebsiteOwnershipEnded,
    WebsiteChanged,
    /// From one environment to another.
    WebsiteMoved(EnvironmentKind, EnvironmentKind),
    WebsiteRemoved,
    KeyCreated,
    KeyReplaced,
    KeyRevoked,
    KeyRevokedUsed,
    KeyLimitsChanged,
    KeyAddressRefused,
    WebhookAdded,
    WebhookChanged,
    WebhookSecretRenewed,
    WebhookSwitchedOff,
    WebhookDeleted,
    AppAdded,
    AppChanged,
    AppTokenRenewed,
    AppRemoved,
    LanguageAdded,
    LanguageRemoved,
    TypeCreated,
    TypeChanged,
    TypeDeleted,
    TypeDraftSaved,
    TypeDraftDiscarded,
    TypePublished,
    TypeArchived,
    TypeReopened,
    TypeJobStopped,
    TypeJobStarted,
    FieldAdded,
    FieldChanged,
    FieldRetired,
    FieldRestored,
    EntryCreated,
    EntryDeleted,
    EntryRestored,
    EntryErased,
    EntryPublished,
    EntryUnpublished,
    ReviewAsked,
    ReviewDecided,
    ChangePlanned,
    PlanCancelled,
    PlanFailed,
    ReleaseStarted,
    ReleaseFinished,
    ReleaseFailed,
    MediaUploaded,
    MediaChanged,
    MediaMoved,
    MediaReplaced,
    MediaVersionRestored,
    MediaVersionErased,
    MediaOpened,
    MediaClosed,
    MediaInfected,
    MediaDeleted,
    MediaRestored,
    MediaErased,
    FolderCreated,
    FolderChanged,
    FolderDeleted,
    AccessDenied,
    SignInPageChanged,
}

impl Action {
    const fn name(self) -> &'static str {
        match self {
            Self::InstallationSetUp => "installation.set_up",
            Self::AccountCreated => "account.created",
            Self::AccountRenamed => "account.renamed",
            Self::SignedIn => "sign_in.succeeded",
            Self::SignedInWithCode => "sign_in.with_code",
            Self::SignedInWithRecoveryCode => "sign_in.with_recovery_code",
            Self::SignedInWithPasskey => "sign_in.with_passkey",
            Self::SignedInWithConnectedAccount => "sign_in.with_connected_account",
            Self::SignInRefused => "sign_in.refused",
            Self::CodeRefused => "sign_in.code_refused",
            Self::SignedOut => "sign_out.succeeded",
            Self::DeviceSignedOut => "devices.signed_out",
            Self::OtherDevicesSignedOut => "devices.others_signed_out",
            Self::CheckedAgain => "check.succeeded",
            Self::CheckRefused => "check.refused",
            Self::TwoStepTurnedOn => "two_step.turned_on",
            Self::TwoStepAppReplaced => "two_step.app_replaced",
            Self::TwoStepTurnedOff => "two_step.turned_off",
            Self::AccountSuspended => "account.suspended",
            Self::AccountOpened => "account.opened",
            Self::SignedOutOnServer => "devices.signed_out_on_server",
            Self::TwoStepReset => "two_step.reset_on_server",
            Self::RecoveryCodesRenewed => "recovery_codes.renewed",
            Self::PasskeyAdded => "passkey.added",
            Self::PasskeyRemoved => "passkey.removed",
            Self::AccountConnected => "connected_account.added",
            Self::AccountDisconnected => "connected_account.removed",
            Self::PasswordChanged => "password.changed",
            Self::PasswordReset => "password.reset",
            Self::PasswordResetRequested => "password.reset_requested",
            Self::EmailConfirmed => "email.confirmed",
            Self::EmailChangeRequested => "email.change_requested",
            Self::EmailChangeStopped => "email.change_stopped",
            Self::EmailChanged => "email.changed",
            Self::ProjectCreated => "project.created",
            Self::ProjectRenamed => "project.renamed",
            Self::ProjectDescribed => "project.described",
            Self::WebsiteDefaultsChanged => "settings.website_changed",
            Self::ContentDefaultsChanged => "settings.content_changed",
            Self::ProjectArchived => "project.archived",
            Self::ProjectReopened => "project.reopened",
            Self::ProjectSuspended => "project.suspended",
            Self::ProjectOpened => "project.opened",
            Self::ProjectLimitsChanged => "project.limits_changed",
            Self::ProjectDeleted => "project.deleted",
            Self::ProjectRestored => "project.restored",
            Self::ProjectErased => "project.erased",
            Self::MemberInvited => "member.invited",
            Self::MemberJoined => "member.joined",
            Self::MemberLeft => "member.left",
            Self::MemberRemoved => "member.removed",
            Self::MemberRoleChanged => "member.role_changed",
            Self::InvitationCancelled => "invitation.cancelled",
            Self::InvitationDeclined => "invitation.declined",
            Self::RoleCreated => "role.created",
            Self::RoleChanged => "role.changed",
            Self::RoleDeleted => "role.deleted",
            Self::EnvironmentAdded => "environment.added",
            Self::EnvironmentChanged => "environment.changed",
            Self::EnvironmentArchived => "environment.archived",
            Self::EnvironmentReopened => "environment.reopened",
            Self::WebsiteAdded => "website.added",
            Self::WebsiteVerified => "website.verified",
            Self::WebsiteRecordMissing => "website.record_missing",
            Self::WebsiteOwnershipEnded => "website.ownership_ended",
            Self::WebsiteChanged => "website.changed",
            Self::WebsiteMoved(from, to) => match (from, to) {
                (Production, Staging) => "website.moved_production_to_staging",
                (Production, Development) => "website.moved_production_to_development",
                (Staging, Production) => "website.moved_staging_to_production",
                (Staging, Development) => "website.moved_staging_to_development",
                (Development, Production) => "website.moved_development_to_production",
                (Development, Staging) => "website.moved_development_to_staging",
                // It stayed where it was, which nobody records as a move.
                _ => "website.changed",
            },
            Self::WebsiteRemoved => "website.removed",
            Self::KeyCreated => "key.created",
            Self::KeyReplaced => "key.replaced",
            Self::KeyRevoked => "key.revoked",
            Self::KeyRevokedUsed => "key.revoked_used",
            Self::KeyLimitsChanged => "key.limits_changed",
            Self::KeyAddressRefused => "key.address_refused",
            Self::WebhookAdded => "webhook.added",
            Self::WebhookChanged => "webhook.changed",
            Self::WebhookSecretRenewed => "webhook.secret_renewed",
            Self::WebhookSwitchedOff => "webhook.switched_off",
            Self::WebhookDeleted => "webhook.deleted",
            Self::AppAdded => "app.added",
            Self::AppChanged => "app.changed",
            Self::AppTokenRenewed => "app.token_renewed",
            Self::AppRemoved => "app.removed",
            Self::LanguageAdded => "language.added",
            Self::LanguageRemoved => "language.removed",
            Self::TypeCreated => "type.created",
            Self::TypeChanged => "type.changed",
            Self::TypeDeleted => "type.deleted",
            Self::TypeDraftSaved => "type.draft_saved",
            Self::TypeDraftDiscarded => "type.draft_discarded",
            Self::TypePublished => "type.published",
            Self::TypeArchived => "type.archived",
            Self::TypeReopened => "type.reopened",
            Self::TypeJobStopped => "type.job_stopped",
            Self::TypeJobStarted => "type.job_started",
            Self::FieldAdded => "field.added",
            Self::FieldChanged => "field.changed",
            Self::FieldRetired => "field.retired",
            Self::FieldRestored => "field.restored",
            Self::EntryCreated => "entry.created",
            Self::EntryDeleted => "entry.deleted",
            Self::EntryRestored => "entry.restored",
            Self::EntryErased => "entry.erased",
            Self::EntryPublished => "entry.published",
            Self::EntryUnpublished => "entry.unpublished",
            Self::ReviewAsked => "review.asked",
            Self::ReviewDecided => "review.decided",
            Self::ChangePlanned => "plan.made",
            Self::PlanCancelled => "plan.cancelled",
            Self::PlanFailed => "plan.failed",
            Self::ReleaseStarted => "release.started",
            Self::ReleaseFinished => "release.finished",
            Self::ReleaseFailed => "release.failed",
            Self::MediaUploaded => "media.uploaded",
            Self::MediaChanged => "media.changed",
            Self::MediaMoved => "media.moved",
            Self::MediaReplaced => "media.replaced",
            Self::MediaVersionRestored => "media.version_restored",
            Self::MediaVersionErased => "media.version_erased",
            Self::MediaOpened => "media.made_public",
            Self::MediaClosed => "media.made_private",
            Self::MediaInfected => "media.infected",
            Self::MediaDeleted => "media.deleted",
            Self::MediaRestored => "media.restored",
            Self::MediaErased => "media.erased",
            Self::FolderCreated => "media_folder.created",
            Self::FolderChanged => "media_folder.changed",
            Self::FolderDeleted => "media_folder.deleted",
            Self::AccessDenied => "access.denied",
            Self::SignInPageChanged => "installation.sign_in_page_changed",
        }
    }
}

/// `actor` is a person who proved who they are. `account` is the account it happened to, if there is one.
/// Call it with the transaction of the change itself, so both are saved or neither.
pub async fn record(
    db: &mut PgConnection,
    client: &Client,
    action: Action,
    actor: Option<UserId>,
    account: Option<UserId>,
) -> Result<(), Error> {
    let target = account.map(|user| ("user", user.0));
    save(db, client, action, None, actor, target).await
}

/// For something that happened in a project. The target is a kind and an ID, never a name.
pub async fn record_in(
    db: &mut ProjectDb,
    client: &Client,
    action: Action,
    actor: Option<UserId>,
    target: (&'static str, Uuid),
) -> Result<(), Error> {
    let project = db.project;
    save(db, client, action, Some(project), actor, Some(target)).await
}

async fn save(
    db: &mut PgConnection,
    client: &Client,
    action: Action,
    project: Option<ProjectId>,
    actor: Option<UserId>,
    target: Option<(&'static str, Uuid)>,
) -> Result<(), Error> {
    sqlx::query(
        "insert into audit_events (id, project_id, actor_id, action, target_type, target_id, device_label, address, request_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(actor)
    .bind(action.name())
    .bind(target.map(|(kind, _)| kind))
    .bind(target.map(|(_, id)| id))
    .bind(&client.device)
    .bind(client.address)
    .bind(client.request_id)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Event {
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    /// Fixed words.
    #[schema(example = "sign_in.with_code")]
    pub action: String,
    #[schema(example = "Firefox on Linux")]
    pub device: String,
    pub address: String,
}

#[derive(Serialize, ToSchema)]
pub struct Activity {
    pub events: Vec<Event>,
    /// Older events exist.
    pub more: bool,
}

/// What happened to one account, newest first. `before` is the last event of the page before.
pub async fn about(
    database: &PgPool,
    account: UserId,
    before: Option<Uuid>,
    most: usize,
) -> Result<Activity, Error> {
    let events = sqlx::query_as::<_, Event>(
        "select id, at, action, device_label as device, host(address) as address from audit_events
         where target_type = 'user' and target_id = $1 and project_id is null
           and ($2::uuid is null or (at, id) < (select e.at, e.id from audit_events e where e.id = $2 and e.target_id = $1))
         order by at desc, id desc limit $3",
    );
    let mut events = events
        .bind(account)
        .bind(before)
        .bind(i64::try_from(most + 1).map_err(|_| Error::Internal)?)
        .fetch_all(database)
        .await?;
    let more = events.len() > most;
    events.truncate(most);
    Ok(Activity { events, more })
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct ProjectEvent {
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    /// Fixed words.
    #[schema(example = "member.invited")]
    pub action: String,
    /// Empty when the worker did it, or when that account is gone.
    pub who: Option<String>,
    #[schema(example = "Firefox on Linux")]
    pub device: String,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectActivity {
    pub events: Vec<ProjectEvent>,
    /// Older events exist.
    pub more: bool,
}

/// What happened in one project, newest first. `before` is the last event of the page before.
pub async fn in_project(
    db: &mut ProjectDb,
    before: Option<Uuid>,
    most: usize,
) -> Result<ProjectActivity, Error> {
    let project = db.project;
    let events = sqlx::query_as::<_, ProjectEvent>(
        "select e.id, e.at, e.action, u.name as who, e.device_label as device
         from audit_events e left join actors u on u.id = e.actor_id
         where e.project_id = $1
           and ($2::uuid is null or (e.at, e.id) < (select b.at, b.id from audit_events b where b.id = $2 and b.project_id = $1))
         order by e.at desc, e.id desc limit $3",
    );
    let mut events = events
        .bind(project)
        .bind(before)
        .bind(i64::try_from(most + 1).map_err(|_| Error::Internal)?)
        .fetch_all(&mut **db)
        .await?;
    let more = events.len() > most;
    events.truncate(most);
    Ok(ProjectActivity { events, more })
}

/// What happened to one file, the newest first. Without the device, because everybody in the project may read this.
pub async fn of_media(
    db: &mut ProjectDb,
    media: MediaId,
    most: i64,
) -> Result<Vec<MediaEvent>, Error> {
    let events = sqlx::query_as(
        "select e.at, e.action, u.name as who from audit_events e left join actors u on u.id = e.actor_id
         where e.project_id = $1 and e.target_type = 'media' and e.target_id = $2 order by e.at desc, e.id desc limit $3",
    );
    Ok(events
        .bind(db.project)
        .bind(media)
        .bind(most)
        .fetch_all(&mut **db)
        .await?)
}

/// The newest refused sign-in of the last 7 days.
pub async fn last_refused(
    database: &PgPool,
    account: UserId,
) -> Result<Option<OffsetDateTime>, Error> {
    let at = sqlx::query_scalar(
        "select max(at) from audit_events
         where target_id = $1 and action in ('sign_in.refused', 'sign_in.code_refused') and at > now() - interval '7 days'",
    );
    Ok(at.bind(account).fetch_one(database).await?)
}
