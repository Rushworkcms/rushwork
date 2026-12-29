pub mod client;
pub mod cookies;
pub mod csrf;
pub mod limiter;

use std::{collections::BTreeMap, time::Instant};

use axum::{
    Json,
    extract::{MatchedPath, Request},
    http::{HeaderName, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use tracing::Instrument;
use uuid::Uuid;

use crate::error::{Error, ErrorBody, ErrorDetails};

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// Ties an audit event to its log line and to what the person sees.
#[derive(Clone, Copy)]
pub struct RequestId(pub Uuid);

/// The outermost step: request ID, one log line, safe headers and the error format.
/// The log holds the route pattern, never the real path, query, body or cookies.
pub async fn observe(mut request: Request, next: Next) -> Response {
    // Always our own ID. One sent by the client could forge or confuse the log.
    let id = Uuid::now_v7();
    request.extensions_mut().insert(RequestId(id));
    let id = id.to_string();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "none".to_owned(), |path| path.as_str().to_owned());
    let span = tracing::info_span!("request", id = %id, method = %request.method(), route = %route);
    let started = Instant::now();

    let mut response = next.run(request).instrument(span.clone()).await;
    let status = response.status();
    if status.is_client_error() || status.is_server_error() {
        response = explain(response, &id);
    }
    span.in_scope(|| {
        tracing::info!(
            status = status.as_u16(),
            ms = started.elapsed().as_millis() as u64,
            "answered"
        )
    });

    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&id) {
        headers.insert(REQUEST_ID, value);
    }
    // The delivery API sets its own.
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
    );
    response
}

fn explain(response: Response, id: &str) -> Response {
    let error = response
        .extensions()
        .get::<Error>()
        .cloned()
        .unwrap_or_else(|| Error::from_status(response.status()));
    let allow = response.headers().get(header::ALLOW).cloned();
    let (code, message) = (error.parts().1, error.to_string());
    let (mut fields, mut problems, mut retry_after_seconds) = (BTreeMap::new(), Vec::new(), None);
    match error {
        Error::InvalidFields(found) => fields = found.into_iter().collect(),
        Error::InvalidContent(found) => problems = found,
        Error::TooMany(seconds) => retry_after_seconds = Some(seconds),
        _ => {}
    }
    let body = ErrorBody {
        error: ErrorDetails {
            code,
            message,
            request_id: id.to_owned(),
            fields,
            problems,
            retry_after_seconds,
        },
    };
    let mut answer = (response.status(), Json(body)).into_response();
    if let Some(seconds) = retry_after_seconds {
        answer
            .headers_mut()
            .insert(header::RETRY_AFTER, seconds.into());
    }
    if let Some(allow) = allow {
        answer.headers_mut().insert(header::ALLOW, allow);
    }
    answer
}

pub fn after_panic(_: Box<dyn std::any::Any + Send>) -> Response {
    // The panic text can hold request data, so it is not logged here.
    tracing::error!("A handler stopped unexpectedly");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}
