//! Stable shared probe cases for consumer adapter contract tests.
//!
//! This module is available to downstream tests with the `test-support`
//! feature. It has no Actix dependency, so consumers can compare their own
//! route responses with the shared wire contract.

use super::{ProbeKind, ProbeOutcome, ProbeState};

/// One truth-table row with both compatible response bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeCompatibilityFixture {
    /// The independently observed probe kind.
    pub kind: ProbeKind,
    /// The state observed for this probe invocation.
    pub observed: ProbeState,
    /// The projected health result.
    pub outcome: ProbeOutcome,
    /// The expected HTTP status code for both representations.
    pub status_code: u16,
    /// Corbusier-compatible plain-text body.
    pub plain_body: &'static str,
    /// Wildside-compatible JSON body with one named check.
    pub named_json_body: &'static str,
}

const FIXTURES: [ProbeCompatibilityFixture; 6] = [
    ProbeCompatibilityFixture {
        kind: ProbeKind::Liveness,
        observed: ProbeState::Healthy,
        outcome: ProbeOutcome::Pass,
        status_code: 200,
        plain_body: "ok",
        named_json_body: r#"{"status":"pass","checks":{"liveness":{"status":"pass"}}}"#,
    },
    ProbeCompatibilityFixture {
        kind: ProbeKind::Liveness,
        observed: ProbeState::Degraded,
        outcome: ProbeOutcome::Pass,
        status_code: 200,
        plain_body: "ok",
        named_json_body: r#"{"status":"pass","checks":{"liveness":{"status":"pass"}}}"#,
    },
    ProbeCompatibilityFixture {
        kind: ProbeKind::Liveness,
        observed: ProbeState::Unhealthy,
        outcome: ProbeOutcome::Fail,
        status_code: 503,
        plain_body: "unavailable",
        named_json_body: r#"{"status":"fail","checks":{"liveness":{"status":"fail"}}}"#,
    },
    ProbeCompatibilityFixture {
        kind: ProbeKind::Readiness,
        observed: ProbeState::Healthy,
        outcome: ProbeOutcome::Pass,
        status_code: 200,
        plain_body: "ok",
        named_json_body: r#"{"status":"pass","checks":{"readiness":{"status":"pass"}}}"#,
    },
    ProbeCompatibilityFixture {
        kind: ProbeKind::Readiness,
        observed: ProbeState::Degraded,
        outcome: ProbeOutcome::Fail,
        status_code: 503,
        plain_body: "unavailable",
        named_json_body: r#"{"status":"fail","checks":{"readiness":{"status":"fail"}}}"#,
    },
    ProbeCompatibilityFixture {
        kind: ProbeKind::Readiness,
        observed: ProbeState::Unhealthy,
        outcome: ProbeOutcome::Fail,
        status_code: 503,
        plain_body: "unavailable",
        named_json_body: r#"{"status":"fail","checks":{"readiness":{"status":"fail"}}}"#,
    },
];

/// Return the literal six-row matrix used by downstream compatibility tests.
///
/// # Examples
///
/// ```
/// use actix_v2a::probes::test_support::compatibility_fixtures;
///
/// assert_eq!(
///     compatibility_fixtures().len(),
///     6,
///     "all probe combinations are covered"
/// );
/// ```
pub const fn compatibility_fixtures() -> &'static [ProbeCompatibilityFixture; 6] { &FIXTURES }
