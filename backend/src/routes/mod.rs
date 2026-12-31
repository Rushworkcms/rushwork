mod health;

use std::time::Duration;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::StatusCode,
    middleware::{from_fn, from_fn_with_state},
    routing::{delete, get, patch, post},
};
use tower::ServiceBuilder;
use tower_http::{
    catch_panic::CatchPanicLayer, limit::RequestBodyLimitLayer, timeout::TimeoutLayer,
};
use utoipa::{
    OpenApi,
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
};

use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::{self, csrf},
    modules::{
        api_keys::handlers as keys,
        apps::handlers as apps,
        auth::handlers::{self as auth, connected, devices, passkeys, two_step},
        collaboration::handlers as people,
        content::{
            builder, handlers as content, jobs::handlers as type_jobs, publish,
            releases::handlers as releases, workflow,
        },
        delivery, installation,
        media::{bulk, dto::MediaSort, handlers as media, history, organize},
        projects::handlers as projects,
        usage::handlers as usage,
        webhooks::handlers as webhooks,
        websites::handlers as websites,
    },
};

/// For everything but documents, which have their own limit on their route.
const MAX_BODY: usize = 64 * 1024;
const MAX_DOCUMENT: usize = 512 * 1024;
/// The draft of a type with 60 fields.
const MAX_DRAFT: usize = 256 * 1024;
pub const MAX_TIME: Duration = Duration::from_secs(15);

pub fn router(app: App) -> Router {
    // Every route in here is behind the CSRF guard. A write that skips it cannot be added by accident.
    let api = Router::new()
        .route("/setup", get(auth::setup_state).post(auth::setup))
        .route(
            "/installation/sign-in-page",
            get(installation::sign_in_page).patch(installation::change_sign_in_page),
        )
        .route("/installation/projects", get(projects::all))
        .route(
            "/installation/projects/{project}/suspend",
            post(projects::suspend),
        )
        .route(
            "/installation/projects/{project}/open",
            post(projects::open),
        )
        .route(
            "/installation/projects/{project}/limits",
            get(usage::limits).patch(usage::change_limits),
        )
        .route("/projects", get(projects::list).post(projects::create))
        .route("/projects/names", get(projects::names))
        .route(
            "/projects/{project}",
            get(projects::read)
                .patch(projects::change)
                .delete(projects::delete),
        )
        .route("/projects/{project}/overview", get(projects::overview))
        .route(
            "/projects/{project}/settings",
            get(projects::settings).patch(projects::change_settings),
        )
        .route("/projects/{project}/usage", get(usage::read))
        .route("/projects/{project}/activity", get(projects::activity))
        .route("/projects/{project}/archive", post(projects::archive))
        .route("/projects/{project}/reopen", post(projects::reopen))
        .route("/projects/{project}/restore", post(projects::restore))
        .route("/projects/{project}/members", get(people::members))
        .route(
            "/projects/{project}/members/{user_id}",
            get(people::member)
                .patch(people::give_role)
                .delete(people::remove),
        )
        .route(
            "/projects/{project}/members/{user_id}/permissions",
            get(people::member_permissions),
        )
        .route(
            "/projects/{project}/roles",
            get(people::roles).post(people::add_role),
        )
        .route(
            "/projects/{project}/roles/{role_id}",
            patch(people::change_role).delete(people::delete_role),
        )
        .route(
            "/projects/{project}/invitations",
            get(people::list_invitations).post(people::invite),
        )
        .route(
            "/projects/{project}/invitations/{invitation_id}",
            delete(people::cancel_invitation),
        )
        .route("/invitations/inspect", post(people::inspect))
        .route("/invitations/accept", post(people::accept))
        .route("/invitations/decline", post(people::decline))
        .route(
            "/projects/{project}/environments",
            get(websites::environments).post(websites::add_environment),
        )
        .route(
            "/projects/{project}/environments/{environment_id}",
            get(websites::environment).patch(websites::change_environment),
        )
        .route(
            "/projects/{project}/environments/{environment_id}/archive",
            post(websites::archive_environment),
        )
        .route(
            "/projects/{project}/environments/{environment_id}/reopen",
            post(websites::reopen_environment),
        )
        .route(
            "/projects/{project}/websites",
            get(websites::list).post(websites::add),
        )
        .route(
            "/projects/{project}/websites/{website_id}",
            get(websites::read)
                .patch(websites::change)
                .delete(websites::remove),
        )
        .route(
            "/projects/{project}/websites/{website_id}/check",
            post(websites::check),
        )
        .route(
            "/projects/{project}/websites/{website_id}/check-connection",
            post(websites::check_connection),
        )
        .route(
            "/projects/{project}/websites/{website_id}/new-record",
            post(websites::new_record),
        )
        .route(
            "/projects/{project}/keys",
            get(keys::list).post(keys::create),
        )
        .route(
            "/projects/{project}/keys/{key_id}",
            get(keys::read).patch(keys::change),
        )
        .route(
            "/projects/{project}/explorer/pass",
            post(delivery::explorer::pass),
        )
        .route(
            "/projects/{project}/keys/{key_id}/replace",
            post(keys::replace),
        )
        .route(
            "/projects/{project}/keys/{key_id}/revoke",
            post(keys::revoke),
        )
        .route(
            "/projects/{project}/languages",
            get(content::list_languages).post(content::add_language),
        )
        .route(
            "/projects/{project}/languages/{language}",
            delete(content::remove_language),
        )
        .route(
            "/projects/{project}/types",
            get(content::list_types).post(content::add_type),
        )
        .route(
            "/projects/{project}/types/{type_id}",
            patch(content::change_type).delete(content::delete_type),
        )
        .route(
            "/projects/{project}/types/{type_id}/draft",
            get(builder::read_draft)
                .put(builder::save_draft)
                .delete(builder::discard_draft)
                .layer(DefaultBodyLimit::max(MAX_DRAFT)),
        )
        .route(
            "/projects/{project}/types/{type_id}/draft/check",
            post(builder::check_draft),
        )
        .route(
            "/projects/{project}/types/{type_id}/draft/from/{number}",
            post(builder::draft_from),
        )
        .route(
            "/projects/{project}/types/{type_id}/publish",
            post(builder::publish_type),
        )
        .route(
            "/projects/{project}/types/{type_id}/versions",
            get(builder::list_versions),
        )
        .route(
            "/projects/{project}/types/{type_id}/versions/{number}",
            get(builder::read_version),
        )
        .route(
            "/projects/{project}/types/{type_id}/uses",
            get(builder::uses),
        )
        .route(
            "/projects/{project}/types/{type_id}/archive",
            post(builder::archive),
        )
        .route(
            "/projects/{project}/types/{type_id}/reopen",
            post(builder::reopen),
        )
        .route(
            "/projects/{project}/types/{type_id}/jobs",
            get(type_jobs::list_jobs),
        )
        .route(
            "/projects/{project}/types/{type_id}/jobs/{job_id}/stop",
            post(type_jobs::stop_job),
        )
        .route(
            "/projects/{project}/types/{type_id}/jobs/{job_id}/retry",
            post(type_jobs::retry_job),
        )
        .route("/projects/{project}/field-kinds", get(content::field_kinds))
        .route(
            "/projects/{project}/types/{type_id}/schema",
            get(content::read_schema),
        )
        .route(
            "/projects/{project}/types/{type_id}/fields",
            post(content::add_field),
        )
        .route(
            "/projects/{project}/types/{type_id}/order",
            post(content::order_fields),
        )
        .route(
            "/projects/{project}/fields/{field_id}",
            patch(content::change_field),
        )
        .route(
            "/projects/{project}/fields/{field_id}/retire",
            post(content::retire_field),
        )
        .route(
            "/projects/{project}/fields/{field_id}/restore",
            post(content::restore_field),
        )
        .route(
            "/projects/{project}/entries",
            get(content::list)
                .post(content::create)
                .layer(DefaultBodyLimit::max(MAX_DOCUMENT)),
        )
        .route(
            "/projects/{project}/entries/check",
            post(content::check_entry).layer(DefaultBodyLimit::max(MAX_DOCUMENT)),
        )
        .route(
            "/projects/{project}/entries/{entry_id}",
            get(content::read).delete(content::delete),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/document",
            get(content::read_document)
                .post(content::save_document)
                .layer(DefaultBodyLimit::max(MAX_DOCUMENT)),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/versions",
            get(content::versions),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/uses",
            get(content::uses),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/restore",
            post(content::restore),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/publish",
            post(publish::publish),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/unpublish",
            post(publish::unpublish),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/preview",
            post(publish::start_preview),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/review",
            post(workflow::ask_review),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/review/decision",
            post(workflow::decide_review),
        )
        .route(
            "/projects/{project}/entries/{entry_id}/plans",
            post(workflow::make_plan),
        )
        .route("/projects/{project}/plans", get(workflow::list_plans))
        .route(
            "/projects/{project}/plans/{plan_id}",
            delete(workflow::cancel_plan),
        )
        .route(
            "/projects/{project}/webhooks",
            get(webhooks::list).post(webhooks::add),
        )
        .route(
            "/projects/{project}/webhooks/{webhook_id}",
            get(webhooks::read)
                .patch(webhooks::change)
                .delete(webhooks::delete),
        )
        .route(
            "/projects/{project}/webhooks/{webhook_id}/new-secret",
            post(webhooks::new_secret),
        )
        .route(
            "/projects/{project}/webhooks/{webhook_id}/test",
            post(webhooks::test),
        )
        .route(
            "/projects/{project}/webhooks/{webhook_id}/messages",
            get(webhooks::messages),
        )
        .route(
            "/projects/{project}/webhook-messages/{message_id}/again",
            post(webhooks::again),
        )
        .route(
            "/projects/{project}/environments/{environment_id}/promotions",
            get(releases::compare).post(releases::start),
        )
        .route(
            "/projects/{project}/environments/{environment_id}/promotions/check",
            post(releases::check),
        )
        .route("/projects/{project}/releases", get(releases::list))
        .route(
            "/projects/{project}/releases/{release_id}",
            get(releases::read),
        )
        .route("/projects/{project}/apps", get(apps::list).post(apps::add))
        .route(
            "/projects/{project}/apps/{app_id}",
            patch(apps::change).delete(apps::remove),
        )
        .route(
            "/projects/{project}/apps/{app_id}/new-token",
            post(apps::new_token),
        )
        .route(
            "/projects/{project}/media",
            get(media::list).post(media::start),
        )
        .route(
            "/projects/{project}/media/folders",
            get(organize::tree).post(organize::add_folder),
        )
        .route(
            "/projects/{project}/media/folders/{folder_id}",
            patch(organize::change_folder).delete(organize::delete_folder),
        )
        .route("/projects/{project}/media/bulk", post(bulk::change))
        .route("/projects/{project}/media/zip", get(bulk::download))
        .route(
            "/projects/{project}/media/{media_id}",
            get(media::read).patch(media::change).delete(media::delete),
        )
        .route(
            "/projects/{project}/media/{media_id}/uploaded",
            post(media::uploaded),
        )
        .route(
            "/projects/{project}/media/{media_id}/uses",
            get(media::uses),
        )
        .route(
            "/projects/{project}/media/{media_id}/parts",
            post(media::part),
        )
        .route(
            "/projects/{project}/media/{media_id}/file",
            get(media::file),
        )
        .route(
            "/projects/{project}/media/{media_id}/visibility",
            post(media::change_visibility),
        )
        .route(
            "/projects/{project}/media/{media_id}/restore",
            post(organize::restore),
        )
        .route(
            "/projects/{project}/media/{media_id}/erase",
            post(organize::erase_now),
        )
        .route(
            "/projects/{project}/media/{media_id}/scan",
            post(organize::scan),
        )
        .route(
            "/projects/{project}/media/{media_id}/replace",
            post(history::replace),
        )
        .route(
            "/projects/{project}/media/{media_id}/versions",
            get(history::list),
        )
        .route(
            "/projects/{project}/media/{media_id}/versions/{version_id}",
            delete(history::erase),
        )
        .route(
            "/projects/{project}/media/{media_id}/versions/{version_id}/restore",
            post(history::restore),
        )
        .route(
            "/projects/{project}/media/{media_id}/activity",
            get(history::activity),
        )
        .route("/auth/csrf", get(auth::csrf_token))
        .route("/auth/session", get(auth::session))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/register", post(auth::register))
        .route(
            "/auth/email/resend-verification",
            post(auth::resend_confirmation),
        )
        .route("/auth/email/verify", post(auth::confirm_email))
        .route(
            "/auth/email/change",
            post(auth::change_email).delete(auth::stop_email_change),
        )
        .route("/auth/email/change/confirm", post(auth::confirm_new_email))
        .route(
            "/auth/email/change/stop",
            post(auth::stop_email_change_by_link),
        )
        .route("/auth/password/forgot", post(auth::forgot_password))
        .route("/auth/password/reset", post(auth::reset_password))
        .route("/auth/password/change", post(auth::change_password))
        .route("/auth/step-up", post(two_step::check_again))
        .route(
            "/auth/passkeys/sign-in/start",
            post(passkeys::start_sign_in),
        )
        .route("/auth/passkeys/sign-in", post(passkeys::sign_in))
        .route("/auth/passkeys/step-up/start", post(passkeys::start_check))
        .route("/auth/passkeys/step-up", post(passkeys::check))
        .route("/account/passkeys/start", post(passkeys::start_adding))
        .route("/account/passkeys", post(passkeys::add))
        .route("/account/passkeys/{passkey_id}", delete(passkeys::remove))
        .route(
            "/auth/providers/{provider}/start",
            post(connected::start_sign_in),
        )
        .route(
            "/auth/providers/{provider}/callback",
            get(connected::come_back),
        )
        .route(
            "/account/connected-accounts/{key}/start",
            post(connected::start_connecting),
        )
        .route(
            "/account/connected-accounts/{key}",
            delete(connected::remove),
        )
        .route("/auth/mfa/totp/setup", post(two_step::add_app))
        .route("/auth/mfa/totp/confirm", post(two_step::confirm_app))
        .route("/auth/mfa/totp/verify", post(two_step::verify_code))
        .route(
            "/auth/mfa/recovery-codes/verify",
            post(two_step::verify_recovery_code),
        )
        .route(
            "/auth/mfa/recovery-codes/regenerate",
            post(two_step::renew_recovery_codes),
        )
        .route("/auth/mfa/disable", post(two_step::turn_off))
        .route("/auth/sessions", get(devices::devices))
        .route(
            "/auth/sessions/revoke-all",
            post(devices::sign_out_other_devices),
        )
        .route(
            "/auth/sessions/{session_id}",
            delete(devices::sign_out_device),
        )
        .route("/account/security", get(devices::security))
        .route("/account/activity", get(devices::activity))
        .route(
            "/account/profile",
            get(auth::profile).patch(auth::change_profile),
        )
        .layer(from_fn_with_state(app.clone(), csrf::guard));

    // Read only, with a key instead of a session, so it needs no CSRF guard.
    let delivery = Router::new()
        .route("/key", get(delivery::handlers::key))
        .route("/languages", get(delivery::handlers::languages))
        .route("/site", get(delivery::handlers::site))
        .route("/content/{type}", get(delivery::handlers::list))
        .route("/content/{type}/{entry}", get(delivery::handlers::read))
        .route("/single/{type}", get(delivery::handlers::single))
        .route("/media/{id}", get(delivery::handlers::media))
        .layer(from_fn(delivery::access::cors));

    with_layers(
        Router::new()
            .route("/health/live", get(health::live))
            .route("/health/ready", get(health::ready))
            .nest("/api/v1", api)
            .nest("/delivery/v1", delivery)
            .with_state(app),
    )
}

/// Every route passes these steps from top to bottom.
pub fn with_layers(routes: Router) -> Router {
    routes.fallback(async || Error::NotFound).layer(
        ServiceBuilder::new()
            .layer(from_fn(middleware::observe))
            .layer(CatchPanicLayer::custom(middleware::after_panic))
            // Not 408: browsers may send such a request again by themselves.
            .layer(TimeoutLayer::with_status_code(
                StatusCode::SERVICE_UNAVAILABLE,
                MAX_TIME,
            ))
            .layer(DefaultBodyLimit::max(MAX_BODY))
            .layer(RequestBodyLimitLayer::new(MAX_DOCUMENT)),
    )
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Rushwork API",
        description = "The admin API of Rushwork. Every write needs the `x-csrf-token` header with the token from `GET /api/v1/auth/csrf`, and answers `403 csrf_failed` without it. An app sends its token as `Authorization: Bearer` to addresses under `/api/v1/projects/{project}/` instead, and needs neither a session nor that header.",
        license(name = "GNU Affero General Public License, version 3", identifier = "AGPL-3.0-only")
    ),
    paths(
        health::live,
        health::ready,
        installation::sign_in_page,
        installation::change_sign_in_page,
        projects::all,
        projects::suspend,
        projects::open,
        usage::limits,
        usage::change_limits,
        auth::setup_state,
        auth::setup,
        auth::csrf_token,
        auth::session,
        auth::login,
        auth::logout,
        auth::register,
        auth::resend_confirmation,
        auth::confirm_email,
        auth::change_email,
        auth::stop_email_change,
        auth::confirm_new_email,
        auth::stop_email_change_by_link,
        auth::forgot_password,
        auth::reset_password,
        auth::change_password,
        auth::profile,
        auth::change_profile,
        two_step::check_again,
        two_step::add_app,
        two_step::confirm_app,
        two_step::verify_code,
        two_step::verify_recovery_code,
        two_step::renew_recovery_codes,
        two_step::turn_off,
        passkeys::start_sign_in,
        passkeys::sign_in,
        passkeys::start_check,
        passkeys::check,
        passkeys::start_adding,
        passkeys::add,
        passkeys::remove,
        connected::start_sign_in,
        connected::come_back,
        connected::start_connecting,
        connected::remove,
        devices::devices,
        devices::sign_out_device,
        devices::sign_out_other_devices,
        devices::security,
        devices::activity,
        projects::list,
        projects::names,
        projects::create,
        projects::read,
        projects::change,
        projects::settings,
        projects::change_settings,
        projects::delete,
        projects::overview,
        usage::read,
        projects::activity,
        projects::archive,
        projects::reopen,
        projects::restore,
        people::members,
        people::member,
        people::give_role,
        people::remove,
        people::member_permissions,
        people::roles,
        people::add_role,
        people::change_role,
        people::delete_role,
        people::list_invitations,
        people::invite,
        people::cancel_invitation,
        people::inspect,
        people::accept,
        people::decline,
        websites::environments,
        websites::environment,
        websites::add_environment,
        websites::change_environment,
        websites::archive_environment,
        websites::reopen_environment,
        websites::list,
        websites::add,
        websites::read,
        websites::change,
        websites::remove,
        websites::check,
        websites::check_connection,
        websites::new_record,
        keys::list,
        keys::create,
        keys::read,
        keys::change,
        keys::replace,
        keys::revoke,
        content::list_languages,
        content::add_language,
        content::remove_language,
        content::list_types,
        content::add_type,
        builder::read_draft,
        builder::save_draft,
        builder::discard_draft,
        builder::check_draft,
        builder::draft_from,
        builder::publish_type,
        builder::list_versions,
        builder::read_version,
        builder::uses,
        builder::archive,
        builder::reopen,
        type_jobs::list_jobs,
        type_jobs::stop_job,
        type_jobs::retry_job,
        content::field_kinds,
        content::read_schema,
        content::change_type,
        content::delete_type,
        content::add_field,
        content::change_field,
        content::retire_field,
        content::restore_field,
        content::order_fields,
        content::list,
        content::create,
        content::read,
        content::read_document,
        content::check_entry,
        content::save_document,
        content::versions,
        content::uses,
        content::delete,
        content::restore,
        publish::publish,
        publish::unpublish,
        publish::start_preview,
        workflow::ask_review,
        workflow::decide_review,
        workflow::make_plan,
        workflow::list_plans,
        workflow::cancel_plan,
        releases::compare,
        releases::check,
        releases::start,
        releases::list,
        releases::read,
        webhooks::list,
        webhooks::add,
        webhooks::read,
        webhooks::change,
        webhooks::delete,
        webhooks::new_secret,
        webhooks::test,
        webhooks::messages,
        webhooks::again,
        apps::list,
        apps::add,
        apps::change,
        apps::new_token,
        apps::remove,
        media::list,
        media::start,
        media::part,
        media::uploaded,
        media::read,
        media::file,
        media::change,
        media::change_visibility,
        media::uses,
        media::delete,
        organize::restore,
        organize::erase_now,
        organize::scan,
        organize::tree,
        organize::add_folder,
        organize::change_folder,
        organize::delete_folder,
        bulk::change,
        bulk::download,
        history::replace,
        history::list,
        history::restore,
        history::erase,
        history::activity,
        delivery::handlers::key,
        delivery::handlers::languages,
        delivery::handlers::site,
        delivery::handlers::list,
        delivery::handlers::read,
        delivery::handlers::single,
        delivery::handlers::media,
        delivery::explorer::pass,
    ),
    // A type that only a query uses is not found by itself.
    components(schemas(ErrorBody, MediaSort)),
    modifiers(&KeyScheme)
)]
struct Description;

struct KeyScheme;

impl utoipa::Modify for KeyScheme {
    fn modify(&self, description: &mut utoipa::openapi::OpenApi) {
        let scheme = SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer));
        description
            .components
            .get_or_insert_default()
            .add_security_scheme("key", scheme);
    }
}

pub fn openapi() -> anyhow::Result<String> {
    Ok(serde_json::to_string_pretty(&Description::openapi())?)
}
