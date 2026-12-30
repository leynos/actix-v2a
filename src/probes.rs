//! Project independently observed liveness and readiness states to wire outcomes.
//!
//! The projection owns only the shared finite decision table. Applications
//! observe their own dependencies and register routes at their composition root.

#[cfg(feature = "actix")]
pub mod actix;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

/// Identifies which independently observed health probe is being projected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeKind {
    /// Process liveness, which remains successful while dependencies degrade.
    Liveness,
    /// Readiness to accept traffic, which fails while dependencies degrade.
    Readiness,
}

impl ProbeKind {
    /// Return the stable named-check key used by the JSON representation.
    ///
    /// # Examples
    ///
    /// ```
    /// use actix_v2a::probes::ProbeKind;
    ///
    /// assert_eq!(
    ///     ProbeKind::Readiness.name(),
    ///     "readiness",
    ///     "check key should be stable"
    /// );
    /// ```
    pub const fn name(self) -> &'static str {
        match self {
            Self::Liveness => "liveness",
            Self::Readiness => "readiness",
        }
    }
}

/// Health state observed for one probe invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeState {
    /// The process and its required dependencies are operational.
    Healthy,
    /// The process is operating with a dependency unavailable or impaired.
    Degraded,
    /// The process cannot safely continue its current role.
    Unhealthy,
}

/// Pass or fail result shared by both supported HTTP representations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// The process passes the requested liveness or readiness probe.
    Pass,
    /// The process fails the requested liveness or readiness probe.
    Fail,
}

impl ProbeOutcome {
    /// Return the stable JSON value for this probe result.
    #[cfg(feature = "actix")]
    const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
        }
    }

    /// Return whether this outcome passes its probe.
    #[cfg(any(test, kani))]
    const fn is_pass(self) -> bool { matches!(self, Self::Pass) }
}

/// The immutable projection of one probe kind and its independently observed state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeProjection {
    kind: ProbeKind,
    outcome: ProbeOutcome,
}

impl ProbeProjection {
    /// Return the kind of probe that produced this projection.
    ///
    /// # Examples
    ///
    /// ```
    /// use actix_v2a::probes::{ProbeKind, ProbeState, project};
    ///
    /// let probe = project(ProbeKind::Liveness, ProbeState::Healthy);
    /// assert_eq!(
    ///     probe.kind(),
    ///     ProbeKind::Liveness,
    ///     "projection should preserve the requested probe kind"
    /// );
    /// ```
    pub const fn kind(self) -> ProbeKind { self.kind }

    /// Return the result for this probe.
    ///
    /// # Examples
    ///
    /// ```
    /// use actix_v2a::probes::{ProbeKind, ProbeOutcome, ProbeState, project};
    ///
    /// let probe = project(ProbeKind::Readiness, ProbeState::Healthy);
    /// assert_eq!(
    ///     probe.outcome(),
    ///     ProbeOutcome::Pass,
    ///     "healthy readiness should pass"
    /// );
    /// ```
    pub const fn outcome(self) -> ProbeOutcome { self.outcome }
}

/// Project a single observed health state to liveness or readiness semantics.
///
/// Each call accepts one observation. A service may observe and project the
/// two probe kinds separately when their underlying checks have different
/// ownership or timing.
///
/// # Examples
///
/// ```
/// use actix_v2a::probes::{ProbeKind, ProbeOutcome, ProbeState, project};
///
/// let readiness = project(ProbeKind::Readiness, ProbeState::Degraded);
/// assert_eq!(
///     readiness.outcome(),
///     ProbeOutcome::Fail,
///     "degraded readiness must fail"
/// );
/// ```
pub const fn project(kind: ProbeKind, observed: ProbeState) -> ProbeProjection {
    let outcome = match (kind, observed) {
        (ProbeKind::Liveness, ProbeState::Healthy | ProbeState::Degraded)
        | (ProbeKind::Readiness, ProbeState::Healthy) => ProbeOutcome::Pass,
        (ProbeKind::Liveness | ProbeKind::Readiness, ProbeState::Unhealthy)
        | (ProbeKind::Readiness, ProbeState::Degraded) => ProbeOutcome::Fail,
    };

    ProbeProjection { kind, outcome }
}

#[cfg(test)]
mod tests {
    //! Validate the finite projection and generated observation sequences.

    use proptest::prelude::*;

    use super::{ProbeKind, ProbeState, project, test_support::compatibility_fixtures};

    #[test]
    fn projection_matches_every_named_truth_table_row() {
        for fixture in compatibility_fixtures() {
            assert_eq!(
                project(fixture.kind, fixture.observed).outcome(),
                fixture.outcome,
                "projection should match the row for {:?} with {:?}",
                fixture.kind,
                fixture.observed,
            );
        }
    }

    #[test]
    fn liveness_and_readiness_accept_separate_observations() {
        let liveness = project(ProbeKind::Liveness, ProbeState::Healthy);
        let readiness = project(ProbeKind::Readiness, ProbeState::Degraded);

        assert!(
            liveness.outcome().is_pass(),
            "healthy liveness should pass independently of readiness"
        );
        assert!(
            !readiness.outcome().is_pass(),
            "degraded readiness should fail independently of liveness"
        );
    }

    proptest! {
        #[test]
        fn projection_matches_the_truth_table_for_observation_sequences(
            observations in prop::collection::vec((any::<bool>(), 0_u8..3), 0..32),
        ) {
            for (is_readiness, state_index) in observations {
                let kind = if is_readiness { ProbeKind::Readiness } else { ProbeKind::Liveness };
                let observed = match state_index {
                    0 => ProbeState::Healthy,
                    1 => ProbeState::Degraded,
                    _ => ProbeState::Unhealthy,
                };
                let expected = compatibility_fixtures().iter()
                    .find(|fixture| fixture.kind == kind && fixture.observed == observed)
                    .map(|fixture| fixture.outcome)
                    .expect("the literal matrix includes both kinds and all observed states");

                prop_assert_eq!(
                    project(kind, observed).outcome(),
                    expected,
                    "projection should match the matrix for {:?} with {:?}",
                    kind,
                    observed,
                );
            }
        }
    }
}

#[cfg(kani)]
mod verification {
    //! Prove the relation between liveness and readiness for one observation.

    use super::{ProbeKind, ProbeState, project};

    #[kani::proof]
    fn readiness_pass_implies_liveness_pass_for_the_same_observation() {
        let state = match kani::any::<u8>() {
            0 => ProbeState::Healthy,
            1 => ProbeState::Degraded,
            _ => ProbeState::Unhealthy,
        };
        let liveness = project(ProbeKind::Liveness, state).outcome();
        let readiness = project(ProbeKind::Readiness, state).outcome();

        kani::cover!(
            state == ProbeState::Healthy,
            "healthy observation is reachable"
        );
        kani::cover!(
            state == ProbeState::Degraded,
            "degraded observation is reachable"
        );
        kani::cover!(
            state == ProbeState::Unhealthy,
            "unhealthy observation is reachable"
        );
        if readiness.is_pass() {
            kani::assert(
                liveness.is_pass(),
                "passing readiness for one observation implies passing liveness",
            );
        }
        kani::assert(
            (liveness.is_pass() != readiness.is_pass()) == (state == ProbeState::Degraded),
            "only degraded state distinguishes liveness from readiness",
        );
    }
}
