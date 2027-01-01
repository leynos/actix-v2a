//! The runner-placement judgement: where a lane runs, and for how long.
//!
//! Ubicloud's cache proxy is scoped by ref, and a pull request from a fork
//! cannot obtain an Ubicloud runner at all. A Dependabot pull request is kept
//! off Ubicloud too: hosted minutes cost nothing on a public repository. A
//! lane that names an Ubicloud runner therefore selects it by an expression
//! that falls back to the hosted pool for a fork or a Dependabot pull request,
//! and states its own ceiling, because an Ubicloud runner is
//! a self-hosted just-in-time runner that GitHub's six-hour cap for hosted
//! jobs does not bound.

use serde_norway::{Mapping, Value};

use super::reader;

/// The hosted runner a fork's or Dependabot's pull request falls back to.
pub const HOSTED_LABEL: &str = "ubuntu-latest";

/// The context value that is true only for a pull request from a fork.
const FORK_CONDITION: &str = "github.event.pull_request.head.repo.fork";

/// The pull request's author, not `github.actor`: the actor is whoever
/// triggered the run, so a person pushing to a Dependabot branch would flip
/// the runner.
const DEPENDABOT_CONDITION: &str = "github.event.pull_request.user.login == 'dependabot[bot]'";

/// The condition under which a pull request falls back to the hosted pool.
fn hosted_condition() -> String { format!("({FORK_CONDITION} || {DEPENDABOT_CONDITION})") }

/// The origin of a run, as far as the runner expression can tell.
#[derive(Clone, Copy, Debug)]
pub enum Origin {
    /// A push or a dispatch: there is no pull request, so the fork value is null.
    NoPullRequest,
    /// A pull request from a branch of this repository.
    SameRepository,
    /// A pull request from a fork.
    Fork,
    /// A pull request this repository's Dependabot opened.
    Dependabot,
}

/// Removes one pair of single quotes, or returns `None` for an unquoted term.
fn unquoted(term: &str) -> Option<&str> { term.trim().strip_prefix('\'')?.strip_suffix('\'') }

/// Returns the label a `runs-on` expression selects for a run, or `None` when
/// it is not the estate's `(<fork> || <dependabot>) && '<hosted>' || '<label>'`
/// shape.
///
/// A literal label is not the shape and returns `None`: a lane that never
/// falls back cannot serve a fork, and a lane that never leaves the hosted
/// pool is not placed at all.
pub fn selected_runner(runs_on: &str, origin: Origin) -> Option<String> {
    let body = runs_on
        .trim()
        .strip_prefix("${{")?
        .strip_suffix("}}")?
        .trim();
    let (condition, arms) = body.split_once(" && ")?;
    let (fork_arm, other_arm) = arms.split_once(" || ")?;
    // The estate-wide switch that moves every lane to the hosted pool is not
    // part of the placement being judged.
    let placed = condition
        .trim()
        .replacen("(vars.UBICLOUD_RUNNERS == 'off' || ", "(", 1);
    if placed != hosted_condition() {
        return None;
    }
    let chosen = match origin {
        Origin::Fork | Origin::Dependabot => fork_arm,
        Origin::NoPullRequest | Origin::SameRepository => other_arm,
    };
    unquoted(chosen).map(str::to_owned)
}

/// Returns why an expression misplaces a lane, one entry per origin it gets
/// wrong; empty when a fork and a Dependabot pull request fall back to hosted and
/// every other run is on the Ubicloud runner class `label`.
pub fn placement_faults(runs_on: &str, label: &str) -> Vec<String> {
    [
        (Origin::NoPullRequest, label),
        (Origin::SameRepository, label),
        (Origin::Fork, HOSTED_LABEL),
        (Origin::Dependabot, HOSTED_LABEL),
    ]
    .into_iter()
    .filter_map(|(origin, wanted)| {
        let chosen = selected_runner(runs_on, origin);
        (chosen.as_deref() != Some(wanted))
            .then(|| format!("{origin:?} selects {chosen:?}, wanted {wanted:?}"))
    })
    .collect()
}

/// Returns a job's `runs-on` as text, whatever shape it is written in.
///
/// A string is itself. A sequence or a mapping (`[ubicloud-standard-2]`,
/// `{ group: ... }`) is rendered as YAML, so a label hidden in one still reads
/// as Ubicloud, and the judgement then rejects it: only the runner-selection expression
/// places a lane.
fn runs_on_text(job: &Mapping) -> Option<String> {
    match reader::get(job, "runs-on")? {
        Value::String(text) => Some(text.clone()),
        other => serde_norway::to_string(other).ok(),
    }
}

/// Returns whether a job's `runs-on`, in any shape, names an Ubicloud runner.
fn names_ubicloud(job: &Mapping) -> bool {
    runs_on_text(job).is_some_and(|text| text.contains("ubicloud"))
}

/// One lane whose runner can be an Ubicloud one.
#[derive(Debug, PartialEq, Eq)]
pub struct Placed {
    /// The workflow file name.
    pub workflow: String,
    /// The job id.
    pub job: String,
    /// The `timeout-minutes` the job states, or `None` when it states none
    /// or states something other than a whole number.
    pub ceiling: Option<u64>,
}

/// Returns every job whose `runs-on` names an Ubicloud runner, in file and
/// job order, with the ceiling it states.
pub fn placed_jobs(all: &reader::Workflows) -> Vec<Placed> {
    all.iter()
        .flat_map(|(workflow, document)| {
            reader::jobs(document)
                .into_iter()
                .filter(|(_, job)| names_ubicloud(job))
                .map(move |(job, mapping)| Placed {
                    workflow: workflow.clone(),
                    job: job.to_owned(),
                    ceiling: reader::get(mapping, "timeout-minutes").and_then(Value::as_u64),
                })
        })
        .collect()
}

/// Returns the `runs-on` text of every placed job, with its name.
pub fn placement_expressions(all: &reader::Workflows) -> Vec<(String, String)> {
    all.iter()
        .flat_map(|(workflow, document)| {
            reader::jobs(document)
                .into_iter()
                .filter(|(_, job)| names_ubicloud(job))
                .filter_map(move |(job, mapping)| {
                    Some((format!("{workflow}: {job}"), runs_on_text(mapping)?))
                })
        })
        .collect()
}
