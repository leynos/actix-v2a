//! Actix Web responders for shared probe projections.
//!
//! These functions preserve both consumer wire formats and apply `no-store`
//! consistently. Route registration and observations stay with each service.

use std::collections::BTreeMap;

use actix_web::{
    HttpResponse,
    HttpResponseBuilder,
    http::{StatusCode, header},
};
use serde::Serialize;

use super::{ProbeOutcome, ProbeProjection};

/// Build Corbusier's compatible plain-text response for one probe.
///
/// Successful probes return status 200 and `ok`. Failed probes return status
/// 503 and `unavailable`. Every response carries `Cache-Control: no-store`.
///
/// # Examples
///
/// ```
/// use actix_v2a::probes::{ProbeKind, ProbeState, actix::plain_text_response, project};
/// use actix_web::http::StatusCode;
///
/// let response = plain_text_response(project(ProbeKind::Liveness, ProbeState::Degraded));
/// assert_eq!(
///     response.status(),
///     StatusCode::OK,
///     "degraded liveness remains live"
/// );
/// ```
pub fn plain_text_response(projection: ProbeProjection) -> HttpResponse {
    let body = match projection.outcome() {
        ProbeOutcome::Pass => "ok",
        ProbeOutcome::Fail => "unavailable",
    };

    with_no_store(HttpResponse::build(status(projection.outcome()))).body(body)
}

/// Build Wildside's named JSON response for one probe.
///
/// The body contains `status` and one named check. Every response carries
/// `Cache-Control: no-store`, matching Wildside's existing policy.
///
/// # Examples
///
/// ```
/// use actix_v2a::probes::{ProbeKind, ProbeState, actix::named_json_response, project};
/// use actix_web::http::StatusCode;
///
/// let response = named_json_response(project(ProbeKind::Readiness, ProbeState::Healthy));
/// assert_eq!(
///     response.status(),
///     StatusCode::OK,
///     "healthy readiness passes"
/// );
/// ```
pub fn named_json_response(projection: ProbeProjection) -> HttpResponse {
    with_no_store(HttpResponse::build(status(projection.outcome())))
        .json(ProbeBody::from(projection))
}

fn status(outcome: ProbeOutcome) -> StatusCode {
    match outcome {
        ProbeOutcome::Pass => StatusCode::OK,
        ProbeOutcome::Fail => StatusCode::SERVICE_UNAVAILABLE,
    }
}

fn with_no_store(mut builder: HttpResponseBuilder) -> HttpResponseBuilder {
    builder.insert_header((header::CACHE_CONTROL, "no-store"));
    builder
}

#[derive(Serialize)]
struct ProbeCheck {
    status: &'static str,
}

#[derive(Serialize)]
struct ProbeBody {
    status: &'static str,
    checks: BTreeMap<&'static str, ProbeCheck>,
}

impl From<ProbeProjection> for ProbeBody {
    fn from(projection: ProbeProjection) -> Self {
        let outcome = projection.outcome();
        Self {
            status: outcome.as_str(),
            checks: BTreeMap::from([(
                projection.kind().name(),
                ProbeCheck {
                    status: outcome.as_str(),
                },
            )]),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Check the exact compatible wire formats for all probe combinations.

    use actix_web::{
        body::to_bytes,
        http::{StatusCode, header},
    };

    use super::{named_json_response, plain_text_response};
    use crate::probes::{project, test_support::compatibility_fixtures};

    #[actix_web::test]
    async fn responders_preserve_compatible_wire_formats() {
        for fixture in compatibility_fixtures() {
            let expected_status = StatusCode::from_u16(fixture.status_code)
                .expect("probe fixtures should contain valid HTTP statuses");
            let projection = project(fixture.kind, fixture.observed);
            let text_response = plain_text_response(projection);
            assert_eq!(
                text_response.status(),
                expected_status,
                "plain-text status should match {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );
            assert_eq!(
                text_response
                    .headers()
                    .get(header::CACHE_CONTROL)
                    .and_then(|value| value.to_str().ok()),
                Some("no-store"),
                "plain-text response should not be cached for {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );
            let text_body = to_bytes(text_response.into_body())
                .await
                .expect("plain-text body should be readable");
            assert_eq!(
                text_body.as_ref(),
                fixture.plain_body.as_bytes(),
                "plain-text body should remain compatible for {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );

            let json_response = named_json_response(projection);
            assert_eq!(
                json_response.status(),
                expected_status,
                "JSON status should match {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );
            assert_eq!(
                json_response
                    .headers()
                    .get(header::CACHE_CONTROL)
                    .and_then(|value| value.to_str().ok()),
                Some("no-store"),
                "JSON response should not be cached for {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );
            assert_eq!(
                json_response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok()),
                Some("application/json"),
                "JSON content type should remain compatible for {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );
            let json_body = to_bytes(json_response.into_body())
                .await
                .expect("JSON body should be readable");
            assert_eq!(
                json_body.as_ref(),
                fixture.named_json_body.as_bytes(),
                "named JSON body should remain compatible for {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );
        }
    }
}
