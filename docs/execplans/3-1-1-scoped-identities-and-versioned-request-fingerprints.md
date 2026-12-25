# 3.1.1 Implement scoped identities and versioned request fingerprints

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: DRAFT (design review applied; awaiting user approval)

Branch: `3-1-1-scoped-identities-and-versioned-request-fingerprints`

Roadmap item: `3.1.1` in `docs/roadmap.md`.

## Purpose / big picture

`actix-v2a` is a Rust library crate (package name `actix_v2a`) that shares HTTP
building blocks between three applications: Wildside, Corbusier, and
Mornington. One of those building blocks is idempotency: letting a client retry
a mutation (a request that changes state) without the mutation happening twice.
The client sends an idempotency key, and the server remembers which keys it has
seen.

Today the crate can parse a key, hash a JSON payload, and compare two hashes.
It cannot say whose key it is. An existing `IdempotencyRecord` holds a key, a
`MutationType`, a `PayloadHash`, and a response snapshot. Nothing in it names
the tenant, the user, or the resource being changed. Two different users who
happen to send the same key therefore look like the same operation, and the
hash carries no marker of which hashing rules produced it, so changing those
rules later would silently make every stored hash meaningless.

After this change a consumer can write the following, and nothing else in the
crate needs to know about its database or its user model.

```rust
use actix_v2a::{
    FingerprintProfile, IdempotencyKey, IdentitySegment, MutationType,
    OperationIdentity, OperationScope, OperationTarget, RequestFingerprinter,
};
use serde_json::json;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let key = IdempotencyKey::new("8e03978e-40d5-43e8-bc93-6894a57f9324")?;
let scope = OperationScope::principal(IdentitySegment::from_text("user-17")?);
let identity = OperationIdentity::new(
    scope,
    MutationType::new("notes")?,
    OperationTarget::resource(IdentitySegment::from_text("note-42")?),
    key,
);

let fingerprinter = RequestFingerprinter::unkeyed(FingerprintProfile::sha256_v1(1));
let stored = fingerprinter.fingerprint(&identity, &json!({"body": "hello"}))?;
let retry = fingerprinter.fingerprint(&identity, &json!({"body": "changed"}))?;

assert!(stored.compare(&retry).is_payload_conflict(), "changed body conflicts");
# Ok(())
# }
```

Three things become observable. First, two identities that differ in tenant,
principal, operation, target, or key never compare equal and never produce the
same canonical bytes, so one user's stored result cannot answer another user's
request. Second, a changed payload under the same identity is reported as a
conflict rather than as a new operation. Third, a fingerprint made under one
set of hashing rules is never silently treated as matching, conflicting with,
or absent relative to a fingerprint made under different rules: the caller is
told the profiles differ and must recompute or refuse.

Everything that exists today keeps working unchanged: `IdempotencyKey`,
`MutationType`, `PayloadHash`, `canonicalize_and_hash`, `IdempotencyRecord`,
`IdempotencyLookupQuery`, `IdempotencyLookupResult`, `ResponseSnapshot`,
`ReplayMetadata`, `extract_idempotency_key`, `map_idempotency_key_error`, and
the two string constants. No existing signature, serialized form, or error
message changes.

This work closes roadmap task 3.1.1 and resolves the first group of open
questions in [ADR 0003](../adrs/adr-0003-mutation-recovery-and-replay.md): how
scope is represented, how identity is encoded without ambiguity, how a
fingerprint records the rules that produced it, how records written before
scope existed are treated, and what may safely be stored when the request
itself is sensitive.

## Constraints

Hard invariants that must hold throughout implementation. Violation requires
escalation, not a workaround.

- C1. Implementation begins only after the user explicitly approves this plan.
  Silence is not approval.
- C2. Every public item listed in "Purpose / big picture" as existing keeps its
  exact signature, derives, serde attributes, serialized form, and error text.
  The re-export list in `src/lib.rs` only grows.
- C3. New identity and fingerprint modules are domain code. They must not
  import `actix_web`, `utoipa`, `tracing` subscribers, or any I/O, clock,
  environment, or database type. `src/idempotency/http.rs` remains the only
  Actix-facing file in `src/idempotency/`.
- C4. The library reads no environment variable and installs no global
  recorder or subscriber. Fingerprint key material is injected by the caller as
  a value.
- C5. The payload fingerprint is associated data and never part of the
  uniqueness key (design section "Scoped operation identity").
- C6. No record written without scope may be reinterpreted as scoped by
  default. Every bridge from an existing type to a new type is an explicitly
  named function (decision D6).
- C7. No `assume`, `admit`, `#[verifier::external_body]`, or equivalent trusted
  shortcut may be added to make a proof pass. An unproved statement stays in
  this plan as unproved.
- C8. Repository rules in `AGENTS.md` apply: no file over 400 lines; module
  `//!` comments; Rustdoc with examples on public APIs; no `unwrap` or `expect`
  outside tests; item-scoped `#[expect(..., reason = "...")]` only as a last
  resort; every `assert!`, `assert_eq!`, and `assert_ne!` carries a diagnostic
  message; en-GB-oxendict spelling; caret dependency requirements.
- C9. Clippy thresholds in `clippy.toml` apply: at most 4 function arguments,
  70 lines per function, nesting depth 4. Whitaker cognitive complexity is
  capped at 9 by `dylint.toml`.
- C10. Tests must not start a cold compiler build or install anything from the
  network (`AGENTS.md`, "No cold compilation in tests" and "No online Cargo
  installations in tests"). This is why compile-time contracts use
  `compile_fail` doctests and not `trybuild` (decision D10).
- C11. Authorized new dependencies are the development dependencies
  `googletest` and `pretty_assertions`. The runtime dependency `hmac` is
  proposed and needs the owner's explicit authorization (decision D5 and "Owner
  decisions"). No other dependency may be added.
- C12. Completed ExecPlans under `docs/execplans/` are historical and must not
  be edited. The roadmap checkbox for 3.1.1 is ticked only in `EP-M5`, after
  all acceptance evidence exists.
- C13. Out of scope, and not to be started under this plan: reservation,
  ownership, completion, and outcome states (roadmap 3.1.2); replay results,
  leases, clocks, waiting, and retention (3.1.3); the conformance harness
  (3.2.1); required and optional header extractors and HTTP status mappings
  (3.2.2, ADR 0004); telemetry (3.2.3); any store trait or persisted record
  struct that carries reservation state; any change to Wildside, Corbusier, or
  Mornington; broadening accepted key syntax beyond UUID.

## Tolerances (exception triggers)

Comparison base is `origin/main` at `f535f24`. Count with the following
commands from the repository root. Every count excludes ExecPlan files,
including this one.

```bash
git diff --numstat origin/main...HEAD -- . ':(exclude)docs/execplans' \
  ':(exclude)tests/snapshots' ':(exclude)Cargo.lock' ':(exclude)typos.toml'
git diff --name-only origin/main...HEAD -- . ':(exclude)docs/execplans' | wc -l
```

Each limit measures net lines (additions minus deletions). Classification is by
whole file. Code is `src/**`, `tests/**/*.rs`, `tests/features/**`, and
`verus/**`. Configuration is `Cargo.toml`, `Netsukefile`, `tools/**`,
`.github/**`, and `typos.local.toml`. Documentation is `docs/**` other than
`docs/execplans/**`. Generated files are excluded from every count:
`Cargo.lock`, `typos.toml`, and `tests/snapshots/**`.

- Files: more than 48 changed non-ExecPlan files stops the work.
- Code: more than 3,600 net lines stops the work.
- Configuration: more than 140 net lines stops the work.
- Documentation: more than 750 net lines stops the work.
- Interface: any public item beyond those named in "Interfaces and
  dependencies", or any change to an existing public item, stops the work.
- Dependencies: any dependency beyond C11 stops the work.
- Architecture: needing a store trait, a persisted record struct, a Cargo
  feature flag, or an Actix type in the new modules stops the work.
- Proof: if the Verus proof of `L-FIELDS-INJECTIVE` is not accepted after
  three distinct proof strategies, or the Kani bridge harness cannot complete
  within 8 GiB and 20 minutes at the minimum bounds in the verification plan,
  stop and escalate with measurements. Do not weaken the statement.
- Iterations: a gate that still fails after three fix attempts stops the work.
- Time: a milestone that consumes more than two working days stops the work.
- Ambiguity: two valid readings that change a persisted byte format or a
  public type stop the work.

Budget rationale. The existing `src/idempotency/` is 730 lines in six files.
Eight earlier plans in `docs/execplans/` set budgets of roughly 350 to 600 net
lines for one Server-Sent Events helper slice and 1,400 net lines and 24 files
for the six-milestone import from Wildside. One plan (`adopt-netsuke.md`)
recorded a single approved file-count raise caused by Markdown reformatting, and
`portwildsidepagination.md` grew after completion without a recorded
escalation. There is no pattern of repeated increases, and no plan recorded
measured line counts, so this estimate is built bottom-up: about 1,150 lines of
production code with Rustdoc and inline unit tests, about 1,250 lines of
integration, behavioural, and property tests, about 450 lines of Verus proof,
and about 200 lines of Kani harness and shared drivers, which is 3,050 lines
plus 18 per cent contingency. The task is larger than earlier slices because it
adds the repository's first formal-verification tooling. If the code limit is
approached before `EP-M3`, treat that as evidence the decomposition is wrong
and escalate.

## Risks

- Risk: a consumer builds with a `serde_json` Cargo feature that changes how
  numbers are stored (`arbitrary_precision`) and so changes canonical bytes.
  Cargo unifies features across a consumer's whole dependency graph, so this
  crate cannot prevent it. Severity: high. Likelihood: low. Mitigation: golden
  vectors with number-bearing payloads in this crate; a public
  `fingerprint_self_test` function a consumer can call in its own test suite
  (decision D8); documentation in the users' guide.
- Risk: Verus proof effort for sequence injectivity exceeds the estimate.
  Severity: medium. Likelihood: medium. Mitigation: `EP-M0` proves the
  two-frame case first; the encoding is chosen to make the inductive step a
  prefix argument; the proof tolerance stops the work before it sprawls.
- Risk: Kani cannot handle heap-allocated byte buffers even at tiny bounds.
  Severity: low. Likelihood: medium. Mitigation: `EP-M0` measures it; the
  fallback is a decode round-trip property test on the production encoder,
  recorded as sampled evidence with a tracked issue (decision D9).
- Risk: adding a proof workflow breaks the CV-005 workflow contract gate
  (`netsuke build test-workflow-contracts`). Severity: medium. Likelihood:
  medium. Mitigation: the workflow is a separate file added in `EP-M5`; if the
  contract gate rejects it, the workflow is dropped from this change and a
  follow-up issue is opened. Proofs remain runnable through Netsuke actions.
- Risk: the owner declines the `hmac` dependency.
  Severity: medium. Likelihood: low. Mitigation: decision D5 records the
  fallback and its cost.
- Risk: the Verus release archive has no upstream checksum, so the first pin
  is trust on first use. Severity: low. Likelihood: certain. Mitigation: the
  owner records the digest (see "Owner decisions"); the developers' guide
  documents how the pin was obtained.
- Risk: Wildside's local copy of the hashing algorithm differs subtly from
  this crate's `canonicalize_and_hash`, so legacy fingerprints would not match
  its stored rows. Severity: medium. Likelihood: low. Mitigation: the legacy
  profile is byte-identical to this crate's existing function and pinned by a
  golden vector; Wildside's adoption task must check that vector against one of
  its own rows. That check is a consumer task and is out of scope here.

## Progress

- [x] (2026-12-25 02:28Z) Reconnaissance, consumer survey, prior-art research,
  and initial draft completed.
- [x] (2026-12-25) Design review by an expert panel applied to the draft.
- [ ] Plan approved by the user.
- [ ] `EP-M0` feasibility probes recorded.
- [ ] `EP-M1` scoped identity and canonical encoding.
- [ ] `EP-M2` encoding proof and bounded bridge.
- [ ] `EP-M3` versioned request fingerprints and legacy adapters.
- [ ] `EP-M4` behavioural, Actix boundary, and compile-time contracts.
- [ ] `EP-M5` documentation, ADR record, proof workflow, and roadmap closure.

## Surprises & discoveries

- Observation: the repository has no `Makefile`. The task brief names
  `make check-fmt`, `make lint`, and `make test`. Evidence:
  `docs/developers-guide.md` states "There is no `Makefile`; run every gate
  through `netsuke build <action>`." Impact: this plan uses
  `netsuke build check-fmt`, `netsuke build lint`, and `netsuke build test`,
  which run the same commands the brief intends.
- Observation: `Cargo.toml` has no `[features]` table, so "the idempotency
  feature" in ADR 0002 means a module, not a Cargo feature. Evidence:
  `Cargo.toml` at `f535f24`. Impact: no feature flag is introduced;
  `--all-features` enables nothing.
- Observation: no Kani or Verus tooling exists in the tree, and `googletest`
  and `pretty_assertions` are not yet dependencies. Evidence: no `tools/`,
  `verus/`, or `cfg(kani)`; `Cargo.toml` development dependencies. Impact:
  `EP-M2` carries the tooling on-ramp; `EP-M1` adds the two test dependencies.
- Observation: `PayloadHash` serializes as a JSON array of 32 integers, and
  `IdempotencyLookupResult::classify` compares hashes only. Evidence:
  `src/idempotency/payload.rs` and `src/idempotency/record.rs`. Impact: the
  legacy adapters must not change either behaviour (C2).
- Observation: Wildside does not depend on `actix_v2a` for idempotency; it
  keeps local copies of the same types and stores `payload_hash` as 32 raw
  bytes scoped by `(key, user_id, mutation_type)`. Corbusier pins `actix_v2a`
  at Git revision `7cc8d8c` and discards the parsed key. Evidence: consumer
  survey on 2026-12-25 (Wildside and Corbusier `main`). Impact: source
  compatibility matters to Corbusier; byte compatibility of the legacy hash
  matters to Wildside's stored rows.
- Observation: `docs/users-guide.md` has no idempotency section at all.
  Evidence: headings at `f535f24`. Impact: `EP-M5` adds a new section and does
  not edit an existing one.

## Decision log

- D1. Decision: operation identity is a concrete value type with five named
  slots, `tenant`, `principal`, `operation`, `target`, and `key`, built from
  validated opaque segments. It is not generic over consumer types. Rationale:
  ADR 0003 asks whether scope should use generic domain wrappers or a validated
  opaque encoding. Generic parameters would push the encoding onto each
  consumer, so unambiguity could not be proved once. The three consumers fit
  the slots directly: Wildside uses principal, operation, and key; Corbusier
  hooks use tenant, operation, target (`hook_id`), and key
  (`trigger_context_id`, already a UUID); Mornington uses principal (actor),
  operation, target, and key. Consumers keep their own newtypes and convert at
  the call site. Rejected: `OperationIdentity<S, T>` with consumer-implemented
  encoding traits. Date/Author: 2026-12-25, planning agent; pending owner
  acceptance.
- D2. Decision: identity has one canonical byte encoding, version 1, built from
  tagged, length-prefixed fields in a fixed order, and a SHA-256 digest of
  those bytes for stores that want a single key. Rationale: the design forbids
  delimiter concatenation. A tag byte, an eight-byte big-endian length, and
  then the value is the standard remedy (the same idea as `encode_string` in
  NIST SP 800-185 TupleHash). It is injective by a short prefix argument, which
  makes the proof tractable. Mornington's design already calls for "a versioned
  collision-resistant digest of actor, operation, target, and key". Stores with
  separate columns (Wildside, Corbusier) use the typed accessors instead of the
  digest. Rejected: JSON or CBOR encoding of a struct, which brings a
  serializer's canonical-form rules into the trusted base. Date/Author:
  2026-12-25, planning agent; pending owner acceptance.
- D3. Decision: a request fingerprint is a pair of profile and 32-byte digest.
  A profile names the algorithm, the consumer's normalization revision, and,
  for keyed algorithms, a key identifier. Comparing fingerprints with different
  profiles yields `ProfileMismatch`, never match, conflict, or absent.
  Rationale: the design requires that "profile changes must not silently bypass
  old records". Making the mismatch a third outcome that the type system forces
  callers to handle is the smallest mechanism that guarantees it. Key rotation
  is a profile change, so it reuses the same path. Date/Author: 2026-12-25,
  planning agent; pending owner acceptance.
- D4. Decision: version 1 profiles keep the crate's existing JSON
  canonicalization (recursive object-key sort by UTF-8 bytes, compact
  `serde_json` output) and do not adopt RFC 8785 (JSON Canonicalization
  Scheme). Rationale: `AGENTS.md` requires reuse of equivalent behaviour. RFC
  8785 would add a dependency and change number and key-order rules, with no
  current consumer needing cross-language fingerprints. A later profile can add
  it without disturbing stored records, which is the point of D3. The
  differences from RFC 8785 are documented so nobody assumes interoperability.
  Date/Author: 2026-12-25, planning agent.
- D5. Decision: sensitive requests use a keyed profile, HMAC-SHA-256 with a
  consumer-held key of at least 32 bytes, implemented with the `hmac` crate.
  Both version 1 algorithms bind the identity digest into the hashed input.
  Rationale: an unkeyed hash of a low-entropy request (a preference toggle, a
  short code) lets anyone who can read the store confirm guesses offline, and
  equal payloads produce equal hashes across users. A keyed hash removes the
  guessing oracle for a reader without the key; binding identity removes
  cross-record equality. Hand-written HMAC is rejected: cryptographic
  constructions are not reimplemented here. Fallback if `hmac` is refused: ship
  only the unkeyed profile, document that sensitive intents must not be
  fingerprinted with it, and record roadmap 3.1.1's threat-model bullet as only
  partly discharged, which requires the owner's explicit acceptance.
  Date/Author: 2026-12-25, planning agent; `hmac` pending owner authorization.
- D6. Decision: legacy migration is explicit and additive. The existing
  algorithm becomes the named profile `legacy-sha256-canonical-json`, reached
  only through `RequestFingerprint::from_legacy_payload_hash`. A legacy record
  gains identity only through `OperationIdentity::adopt_legacy`, which demands
  an explicit scope and target. `OperationScope::legacy_global()` exists so a
  consumer can state that a record was global, and that scope is distinct from
  every scoped identity. No serde default supplies a missing profile.
  Rationale: ADR 0002 states that "legacy records without scope cannot be
  silently assigned new meaning". Compatibility is owed to two real things:
  Wildside's stored 32-byte hashes and Corbusier's pinned use of the existing
  functions. Date/Author: 2026-12-25, planning agent; pending owner acceptance.
- D7. Decision: formal proof with Verus is used for exactly one property,
  injectivity of the canonical field encoding, proved on an independent model.
  Fingerprint comparison, profile parsing, and legacy adapters use tests.
  Rationale: injectivity must hold for sequences of any length and bytes of any
  value, which is unbounded and is the property every isolation claim rests on.
  Comparison is a three-way function with a finite truth table. Collision
  resistance of SHA-256 and the security of HMAC are axioms. Date/Author:
  2026-12-25, planning agent.
- D8. Decision: publish `fingerprint_self_test()`, a function that recomputes
  the crate's built-in golden vectors and returns an error naming the first
  mismatch. Rationale: the feature-unification risk only shows itself in the
  consumer's build, so the check must be callable there. It is a function, not
  a start-up hook, so the library still performs no implicit work. Date/Author:
  2026-12-25, planning agent.
- D9. Decision: Kani is used for one harness that checks injectivity of the
  production encoder directly within small bounds, as the bridge between the
  Verus model and executable code. If `EP-M0` measures it as intractable, the
  bridge falls back to a decode round-trip property test and a tracked issue.
  Rationale: the Verus proof covers a model. Structural resemblance does not
  prove the production code matches it. An exhaustive bounded check over every
  byte value is stronger bridge evidence than sampling, and the kernel is a
  small pure function, which is where Kani fits. Kani is not used for
  fingerprint comparison, where a table suffices. Date/Author: 2026-12-25,
  planning agent.
- D10. Decision: compile-time contracts are expressed as `compile_fail`
  doctests and a signature-pinning integration test, not `trybuild`. Rationale:
  `trybuild` starts its own compiler build and would need a warm-up step and a
  new dependency (C10, C11). Doctests compile against the already built crate.
  Date/Author: 2026-12-25, planning agent.
- D11. Decision: `OperationIdentity` does not implement `Serialize` or
  `Deserialize` in this task. `OperationIdentityDigest`, `FingerprintProfile`,
  and `RequestFingerprint` do. Rationale: a serialized identity struct would be
  a persisted format with no consumer yet. Stores either keep their own columns
  or keep the digest. The persisted record shape belongs to roadmap 3.1.2.
  Date/Author: 2026-12-25, planning agent.
- D12. Decision: the required and optional header extractors described in
  design section "Scoped operation identity" are excluded from this plan.
  Rationale: roadmap 3.2.2 assigns them explicitly, together with ADR 0004's
  status mappings. `extract_idempotency_key` is preserved untouched.
  Date/Author: 2026-12-25, planning agent.

Review-driven revisions are recorded in "Revision note".

## Outcomes & retrospective

Not yet started. At completion, compare the result with "Purpose / big
picture", record which proof obligations were discharged and which fell back to
tests, and reconcile every discovery with ADR 0002, ADR 0003, and the mutation
design before setting the status to `COMPLETE`.

## Context and orientation

The inspected base revision is `f535f24` on `origin/main`. The crate is a
single package, `actix_v2a` version `0.1.0`, edition 2024, `publish = false`,
on toolchain `nightly-2026-12-02`. There are no release tags; consumers pin a
Git revision.

The idempotency code lives in `src/idempotency/`:

- `mod.rs` (28 lines) declares the submodules and re-exports their items.
- `key.rs` (123 lines) defines `IdempotencyKey(Uuid, String)`, which parses a
  UUID and serializes as a string, and `IdempotencyKeyValidationError`.
- `mutation_type.rs` (100 lines) defines `MutationType(String)`, a non-empty
  string without surrounding whitespace, and `MutationTypeValidationError`.
- `payload.rs` (150 lines) defines `PayloadHash([u8; 32])`,
  `PayloadHashError`, and `canonicalize_and_hash(&serde_json::Value)`, which
  sorts object keys recursively, writes compact JSON, and applies SHA-256 from
  the `sha2` crate.
- `record.rs` (198 lines) defines `ResponseSnapshot`, `IdempotencyRecord`,
  `IdempotencyLookupQuery`, `IdempotencyLookupResult` with `classify`, and
  `ReplayMetadata`.
- `http.rs` (131 lines) defines `IDEMPOTENCY_KEY_HEADER`,
  `IDEMPOTENCY_CONFLICT_MESSAGE`, `extract_idempotency_key`, and
  `map_idempotency_key_error`. It is the only file here that imports
  `actix_web`.

`src/lib.rs` re-exports all of these at the crate root. Nothing else in the
crate calls them except `src/openapi/schemas.rs`, which mirrors
`ReplayMetadata` as an OpenAPI schema. Existing tests for this module are plain
`#[test]` functions inside each file. There are no integration tests,
behavioural tests, property tests, snapshots, or proofs for idempotency.

Terms used in this plan:

- A segment is a validated, bounded, opaque byte string naming one tenant,
  principal, or target component.
- A field is a pair of a one-byte tag and a byte string.
- A frame is the encoding of one field: tag, then length as eight big-endian
  bytes, then the bytes.
- Injective means two different inputs never produce the same output.
- A profile is the named set of rules that produced a fingerprint.
- Intent is the validated, normalized request content a consumer chooses to
  fingerprint, before server-generated identifiers or timestamps are added.

Test and gate tooling. The repository has no `Makefile`; gates are Netsuke
actions defined in `Netsukefile`:

- `netsuke build check-fmt` runs `cargo fmt --all -- --check` and
  `mdtablefix --check`.
- `netsuke build lint` runs `cargo doc` with warnings denied,
  `cargo clippy --all-targets --all-features -- -D warnings`, and the Whitaker
  lint suite.
- `netsuke build test` runs `cargo nextest run --all-targets --all-features`
  and then `cargo test --doc --workspace --all-features`.
- `netsuke build markdownlint`, `netsuke build nixie` (Mermaid validation),
  and `netsuke build spelling` cover documentation.
- `netsuke build` with no action runs spelling, workflow contracts,
  `check-fmt`, `lint`, and `test`.

Development dependencies already present are `rstest 0.29.0`,
`rstest-bdd 0.6.0` with `rstest-bdd-macros`, `proptest 1.11`, and
`insta 1.47.2`. Behavioural suites are files named `tests/*_bdd.rs` that bind
scenarios with `#[scenario(path = "tests/features/<name>.feature")]`, keep step
definitions inline, and hold state in a `#[derive(ScenarioState)]` struct of
`Slot<...>` fields; `tests/sse_wire_contract_bdd.rs` is the reference.
Snapshots live in `tests/snapshots/`. Examples in `docs/users-guide.md` are
preceded by `<!-- tested-example: <identifier> -->` and are executed by
`tests/documentation_examples_tests.rs` and
`tests/documentation_examples_bdd.rs`.

Installed on this host but not configured by the repository: `prover-tools` (the
`rust-prover-tools` installer and runner), `cargo-kani` 0.67.0 and 0.68.0,
`cargo-nextest`, `whitaker`, `mdtablefix`, `markdownlint-cli2`, and `nixie`.
Verus is not installed.

Documentation and skills to consult while implementing:

- `docs/shared-mutation-contract-design.md`, sections "Scoped operation
  identity" and "Delivery and compatibility".
- `docs/adrs/adr-0002-scoped-mutation-contracts.md` and
  `docs/adrs/adr-0003-mutation-recovery-and-replay.md`.
- `docs/developers-guide.md` for gates, testing conventions, and file size.
- `docs/complexity-antipatterns-and-refactoring-strategies.md` for keeping
  functions single-purpose and using guard clauses.
- `docs/reliable-testing-in-rust-via-dependency-injection.md` for injecting
  non-deterministic inputs; here it governs how key material reaches the
  fingerprinter.
- `docs/rust-doctest-dry-guide.md` for doctest structure: import items as an
  external crate would, hide boilerplate with `#`, return `Result` from `main`.
- `docs/rust-testing-with-rstest-fixtures.md` for fixtures and `#[case]`
  tables.
- `docs/documentation-style-guide.md` for ADR sections and tested examples.
- `docs/users-guide.md` for the published surface.
- Skills: `rust-router` first, then `rust-types-and-apis`, `rust-errors`,
  `rust-unit-testing`, `proptest`, `verus`, `kani`, `hexagonal-architecture`,
  `arch-decision-records`, and `execplans`. Use `codegraph-mcp` for code
  navigation and `firecrawl-mcp` for external lookups.

Prior art consulted. The IETF draft `draft-ietf-httpapi-idempotency-key-header`
(revision 09) describes an "idempotency fingerprint" and says key reuse with a
different payload should be rejected, which matches the design's conflict
outcome; its status codes belong to roadmap 3.2.2. NIST SP 800-185 defines
TupleHash, whose purpose is hashing a tuple of strings "in an unambiguous way"
by length-prefixing each element. RFC 8785 defines a JSON canonical form that
differs from this crate's in number formatting and key ordering.

## Conformance basis

Upstream artefacts, all at `f535f24`:

- `docs/roadmap.md`, task 3.1.1.
- `docs/adrs/adr-0002-scoped-mutation-contracts.md`, status "Accepted as a
  design boundary".
- `docs/adrs/adr-0003-mutation-recovery-and-replay.md`, status "Proposed".
- `docs/shared-mutation-contract-design.md`.
- `AGENTS.md` as the governing standard.

There is no separate Terms of Reference document.

Requirements derived from them:

- `REQ-SCOPE`: operation identity distinguishes tenant, principal, operation,
  target, and client key (ADR 0002 functional requirements; design "Scoped
  operation identity").
- `REQ-ENCODING`: scope components have an unambiguous, versioned encoding;
  delimiter concatenation is insufficient (design).
- `REQ-CONFLICT`: the same identity with a different payload conflicts; the
  fingerprint is never part of uniqueness (ADR 0002; design).
- `REQ-PROFILE`: each fingerprint stores its profile version, and a profile
  change does not silently bypass old records (design; ADR 0003 technical
  requirements).
- `REQ-NORMALIZED`: fingerprinting is deterministic over validated, normalized
  intent (design; roadmap).
- `REQ-SENSITIVE`: sensitive request fingerprints have a documented and
  validated storage and threat model (design; roadmap).
- `REQ-LEGACY`: existing constructors and serialized records keep working, and
  adding scope does not reinterpret old global records (design "Delivery and
  compatibility"; ADR 0002 risks).
- `REQ-ADAPTERS`: existing UUID parsing and hashing APIs are preserved through
  explicit adapters (roadmap).
- `REQ-DOMAIN`: no domain type depends on Actix request objects or database
  handles (ADR 0002 technical requirements; design "Ownership and reuse").
- `REQ-ADR`: ADR 0003's identity and fingerprint questions are answered and
  recorded with alternatives (ADR 0003 migration plan).

Observed gaps at the base revision:

- `GAP-NO-SCOPE`: no type carries tenant, principal, or target.
- `GAP-NO-PROFILE`: `PayloadHash` has no version or algorithm marker.
- `GAP-NO-THREAT-MODEL`: nothing states what a stored hash reveals.
- `GAP-NO-PROOF-TOOLING`: no Kani or Verus wiring exists.
- `GAP-NO-GUIDE`: the users' guide does not document idempotency.

Trace links:

```plaintext
REQ-SCOPE     -> D1      -> EP-M1 -> INV-ISOLATION      -> scoped_identity.feature
REQ-ENCODING  -> D2, D7  -> EP-M1, EP-M2 -> L-FIELDS-INJECTIVE -> verus/operation_identity_encoding.rs
REQ-CONFLICT  -> D3      -> EP-M3 -> INV-CONFLICT       -> request_fingerprint.feature
REQ-PROFILE   -> D3      -> EP-M3 -> INV-PROFILE-NO-BYPASS -> fingerprint::tests, request_fingerprint.feature
REQ-NORMALIZED-> D4, D8  -> EP-M3 -> INV-DETERMINISTIC  -> proptest, golden vectors
REQ-SENSITIVE -> D5      -> EP-M3, EP-M5 -> INV-KEYED   -> fingerprint::key tests, design threat model
REQ-LEGACY    -> D6      -> EP-M3 -> INV-LEGACY-BYTES   -> legacy golden vector, idempotency_api_preservation_tests.rs
REQ-ADAPTERS  -> D6, D10 -> EP-M3, EP-M4 -> INV-API-PRESERVED -> idempotency_api_preservation_tests.rs
REQ-DOMAIN    -> C3      -> EP-M4 -> INV-NO-ACTIX       -> idempotency_domain_boundary_tests.rs
REQ-ADR       -> D1-D6   -> EP-M5 -> ADR 0003 "Decisions recorded for task 3.1.1"
GAP-NO-PROOF-TOOLING -> EP-M2 -> netsuke build verus, netsuke build kani
GAP-NO-GUIDE  -> EP-M5 -> users' guide tested examples
```

## Verification plan

### Abstract model

The model is independent of Rust types. A byte is a natural number below 256. A
field is a pair `(tag, value)` where `tag` is a byte and `value` is a finite
sequence of bytes whose length is below 2 to the power 64.

```plaintext
be64(n)        = the eight-byte big-endian representation of n, n < 2^64
frame(t, v)    = [t] ++ be64(len(v)) ++ v
encode(fs)     = concatenation of frame(f) for each field f in fs, in order
identity_bytes = [VERSION] ++ encode(fields(identity))
```

`fields(identity)` is the following list, in this order. An absent optional
slot contributes no field. The target contributes one field per segment.

```plaintext
TENANT    (0x01)  zero or one field    value = segment bytes
PRINCIPAL (0x02)  zero or one field    value = segment bytes
OPERATION (0x03)  exactly one field    value = UTF-8 of the operation name
TARGET    (0x04)  zero to eight fields value = segment bytes, in path order
KEY       (0x05)  exactly one field    value = the 16 bytes of the UUID
```

Segment bytes are one kind byte (`0x01` for a UUID, `0x02` for text) followed
by the 16 UUID bytes or 1 to 255 bytes of UTF-8 text. `VERSION` is `0x01`.

The fingerprint input reuses `encode` with its own field list, so one encoder
and one proof serve both:

```plaintext
DOMAIN   (0x10)  value = ASCII "actix-v2a/request-fingerprint"
PROFILE  (0x11)  value = UTF-8 of the profile's canonical text form
IDENTITY (0x12)  value = the 32-byte identity digest
INTENT   (0x13)  value = canonical compact JSON bytes of the intent
```

Preconditions are enforced by construction: segments and operation names are
validated when built, the target path is capped at eight segments, and Rust
slice lengths fit in 64 bits on every supported platform. Malformed inputs are
rejected with typed errors before any encoding happens, so `encode` is total on
values that exist.

Fingerprint comparison is a total function of two `(profile, digest)` pairs:

```plaintext
compare(s, i) = ProfileMismatch   if s.profile != i.profile
              = Match             if s.profile == i.profile and s.digest == i.digest
              = PayloadConflict   otherwise
```

### Invariants and lemmas

- `L-BE64-INJECTIVE`: for `m, n < 2^64`, `be64(m) == be64(n)` implies
  `m == n`, and `len(be64(n)) == 8`.
- `L-FRAME-PREFIX`: if `frame(a) ++ x == frame(b) ++ y` then `a == b` and
  `x == y`. This is the step that makes concatenation safe.
- `L-FIELDS-INJECTIVE`: for all field lists `xs` and `ys`,
  `encode(xs) == encode(ys)` implies `xs == ys`. Establishes `REQ-ENCODING`.
- `L-IDENTITY-FIELDS`: `fields(a) == fields(b)` implies `a == b`, including
  the cases where an optional slot is absent in one and present in the other,
  and where target paths have different lengths.
- `INV-ISOLATION`: two identities that differ in any one of tenant,
  principal, operation, target, or key are unequal, have different canonical
  bytes, and, under `AXIOM-SHA256`, different digests. Follows from
  `L-FIELDS-INJECTIVE` and `L-IDENTITY-FIELDS`. Establishes `REQ-SCOPE`.
- `INV-VERSIONED`: the first canonical byte is the encoding version, and a
  decoder or comparer never treats bytes of an unknown version as version 1.
- `INV-DETERMINISTIC`: fingerprinting the same identity, profile, key, and
  semantically equal intent (same JSON value up to object key order and
  insignificant whitespace) yields the same fingerprint. Establishes
  `REQ-NORMALIZED`.
- `INV-CONFLICT`: under one profile and identity, intents with different
  canonical bytes yield `PayloadConflict`, never `Match`, subject to
  `AXIOM-SHA256`. Establishes `REQ-CONFLICT`.
- `INV-PROFILE-NO-BYPASS`: `compare` returns `Match` only when profiles are
  equal, and `RequestFingerprinter::verify` never returns `Match` or a "not
  found" equivalent when it cannot recompute under the stored profile; it
  returns `Unverifiable`. Establishes `REQ-PROFILE`.
- `INV-KEYED`: a keyed fingerprint depends on the key; the key type cannot be
  serialized, displayed, or printed by `Debug`; keys shorter than 32 bytes are
  rejected. Part of `REQ-SENSITIVE`.
- `INV-IDENTITY-BOUND`: for version 1 algorithms, equal intents under
  different identities yield different digests, subject to `AXIOM-SHA256`.
- `INV-LEGACY-BYTES`: `RequestFingerprint::from_legacy_payload_hash(h)`
  carries exactly the bytes of `h` under the legacy profile, and
  `canonicalize_and_hash` returns the digests it returned at `f535f24`.
  Establishes `REQ-LEGACY`.
- `INV-API-PRESERVED`: every pre-existing public item keeps its signature and
  serialized form. Establishes `REQ-ADAPTERS`.
- `INV-NO-ACTIX`: no file under `src/idempotency/identity/` or
  `src/idempotency/fingerprint/` mentions `actix_web`. Establishes `REQ-DOMAIN`.

### Axioms (trusted, not verified here)

- `AXIOM-SHA256`: SHA-256 as implemented by `sha2 0.11` is collision
  resistant; finding two inputs with one digest is infeasible. Boundary:
  `OperationIdentityDigest` and every fingerprint digest.
- `AXIOM-HMAC`: HMAC-SHA-256 as implemented by `hmac 0.13` is a pseudorandom
  function for a secret key of at least 32 bytes (RFC 2104). Boundary: keyed
  profiles.
- `AXIOM-SERDE-JSON`: for a fixed `serde_json` version and feature set,
  `serde_json::to_vec` of a `Value` is a deterministic function of that value.
  Boundary: `INTENT` bytes. The feature-set condition is exactly the risk that
  `fingerprint_self_test` exposes; golden vectors exercise the real interface.
- `AXIOM-UUID`: `Uuid::as_bytes` is a bijection between UUID values and 16
  bytes. Boundary: `KEY` field and UUID segments.
- `AXIOM-USIZE`: `usize` values fit in 64 bits on supported targets.
  Boundary: the length prefix. A compile-time assertion checks this.
- `AXIOM-VERUS`, `AXIOM-KANI`: the pinned Verus release with Z3 and the pinned
  Kani release with CBMC are sound for the constructs used.

### Methods per obligation

- Obligation: `L-BE64-INJECTIVE`, `L-FRAME-PREFIX`, `L-FIELDS-INJECTIVE`.
  Method: Verus proof on the abstract model. Rationale: the claim quantifies
  over sequences of any length and all byte values; sampling and bounded
  checking cannot establish it, and every isolation claim depends on it.
  Domain: all field lists over `Seq<u8>` values shorter than 2^64. Artefact:
  `verus/operation_identity_encoding.rs`. Evidence: `netsuke build verus`
  reports every proof function verified with zero errors, run with
  `--no-cheating` if the pinned release supports it. Before the inductive lemma
  is written, the top-level theorem must fail to verify (red). Non-vacuity: a
  proof function exhibits two concrete unequal field lists and shows their
  encodings differ, and one exhibits a list satisfying every precondition. As a
  negative control, temporarily change the model's `frame` to omit the length
  (plain concatenation) and confirm the theorem no longer verifies and that a
  concrete counterexample, `[(1, [2]), (1, [])]` against `[(1, []), (1, [2])]`
  under a tag-free variant, is expressible; then revert. Inspect the file for
  `assume`, `admit`, and `external_body`: none permitted.
- Obligation: `L-IDENTITY-FIELDS`.
  Method: Verus proof on the model for the slot structure, plus an `rstest`
  table on production code for each single-slot difference. Rationale: the
  structural argument is a finite case split over tags, cheap to prove
  alongside the main lemma; the table shows the production constructors realize
  each case. Domain: every pair differing in exactly one slot, including absent
  versus present and path-length differences. Artefact:
  `verus/operation_identity_encoding.rs`; `src/idempotency/identity/mod.rs`
  unit tests. Evidence: proof verified; table cases pass. Non-vacuity: the
  table must contain at least one case per slot and one case where only the
  segment kind differs; a mutation that drops the tenant field from `fields`
  must fail the tenant case.
- Obligation: bridge from model to production encoder (`INV-ISOLATION` on
  executable code). Method: Kani bounded model check, with a property test
  alongside. Rationale: the proof is about a model; the production function
  must be shown to behave the same way. Exhaustive checking within bounds
  covers every byte value, which sampling does not. Domain: two symbolic field
  lists of at most 2 fields each, values of at most 2 bytes, symbolic tags;
  unwind bound derived from those limits and confirmed by unwinding assertions.
  Artefact: `#[cfg(kani)]` harness `verify_encode_fields_injective_2x2` in
  `src/idempotency/identity/encoding.rs`; shared driver under
  `#[cfg(any(test, kani))]`. Evidence: `netsuke build kani` reports
  `VERIFICATION:- SUCCESSFUL` and every named cover `SATISFIED`. Non-vacuity:
  covers for "encodings equal" and "encodings differ", and for "a value is
  empty". Mutation control: remove the length prefix in the production encoder
  and confirm the harness fails with a counterexample, then restore. The
  harness drives the production function, not a copy. Residual gap: bounds of 2
  by 2; longer inputs rely on the proptest and on the structural match with the
  proved model. If `EP-M0` shows the harness is intractable, record
  measurements, keep the property test as the bridge, and open a tracked issue.
- Obligation: `INV-ISOLATION`, `INV-VERSIONED` on production types.
  Method: `proptest` over generated identities, plus golden-vector snapshots.
  Rationale: the input space is broad and cheap to generate; the oracle
  (structural equality of the generated identities) is independent of the
  encoder. Domain: optional tenant and principal, UUID and text segments
  including 1-byte and 255-byte text, operation names including multi-byte
  UTF-8, target paths of 0 to 8 segments, random keys. Pairs are generated both
  independently and by mutating one slot. Artefact: `src/idempotency/identity/`
  unit tests; `tests/scoped_identity_vectors_tests.rs` with `insta` snapshots.
  Evidence: properties pass; snapshots record hex of canonical bytes and digest
  for a fixed vector set. Non-vacuity: `prop_assert` classification counts
  confirm that both "equal" and "differ in exactly one slot" classes occur; a
  seeded fault that encodes text segments without the kind byte must be
  rejected by a named regression case. Regression files are committed.
- Obligation: `INV-DETERMINISTIC`, `INV-CONFLICT`, `INV-IDENTITY-BOUND`.
  Method: `proptest` with a generated JSON value strategy and a
  key-order-shuffling transformation; `rstest` named cases for numbers and
  Unicode. Rationale: a metamorphic relation over a broad input space. The
  oracle is `serde_json::Value` equality, independent of the fingerprint code.
  Domain: nested objects and arrays to depth 4, strings, integers, floats,
  booleans, null. Artefact: `src/idempotency/fingerprint/` unit tests.
  Evidence: properties pass with committed regression files. Non-vacuity:
  classification shows shuffled-equal and genuinely different pairs both occur;
  a seeded fault that skips canonicalization must fail the shuffled case.
- Obligation: `INV-PROFILE-NO-BYPASS`.
  Method: `rstest` table over the full comparison truth table, plus a
  `proptest` property that `compare` returns `Match` exactly when both parts
  are equal, plus behavioural scenarios for upgrade and retirement. Rationale:
  the function is finite in shape; the table is the specification. Kani would
  add nothing a table does not already show. Domain: profile equal or different
  in algorithm, revision, or key identifier; digest equal or different;
  `verify` with the stored profile supported, unsupported, and with intent
  unavailable. Artefact: `src/idempotency/fingerprint/mod.rs` unit tests;
  `tests/features/request_fingerprint.feature`. Evidence: all cases pass.
  Non-vacuity: a mutation that compares digests before profiles must fail the
  "same digest, different profile" case, which is constructed explicitly through
  `RequestFingerprint::from_parts`.
- Obligation: `INV-KEYED`.
  Method: `rstest` cases; `compile_fail` doctests. Artefact:
  `src/idempotency/fingerprint/key.rs`. Evidence: two keys give different
  fingerprints for one input; a 31-byte key is rejected; `format!("{key:?}")`
  contains no key byte; serializing a key does not compile. Non-vacuity: the
  doctest must fail for the missing-trait reason; verify once by temporarily
  deriving `Serialize` and watching the doctest fail.
- Obligation: `INV-LEGACY-BYTES`, `INV-API-PRESERVED`.
  Method: golden vectors captured from `f535f24` before any change; a
  signature-pinning integration test. Artefact:
  `tests/idempotency_api_preservation_tests.rs` and snapshots. Evidence: the
  test is written and passing on the base revision first, and still passing at
  the end. Non-vacuity: changing a serde attribute on `IdempotencyRecord`
  locally must fail the snapshot.
- Obligation: `INV-NO-ACTIX`.
  Method: an integration test that reads the new source files through
  `cap_std::fs_utf8` and fails on forbidden imports. Artefact:
  `tests/idempotency_domain_boundary_tests.rs`. Evidence: passes; fails if
  `use actix_web` is added to a new module. Non-vacuity: the test asserts it
  inspected a non-zero number of files.

### Formal verification decision

Verus is warranted for the encoding lemmas and nothing else (D7). It adds a
guarantee for all inputs that no amount of testing gives, on the one property
that every isolation claim reduces to. It leaves unverified the match between
model and code, which Kani and property tests address within stated bounds
(D9), and the cryptographic primitives, which are axioms. Stronger options,
such as verifying the production crate directly with Verus, would require
`vstd` and Verus macros in production code built by this repository's nightly
toolchain and lint suite; that cost is not justified for one function.
Fingerprint comparison, profile text parsing, error formatting, and adapters
are straightforward and are covered by tables, properties, and scenarios.

### Suggested BDD features

Proposed `tests/features/scoped_identity.feature`, bound from
`tests/scoped_identity_bdd.rs` (`REQ-SCOPE`, `REQ-LEGACY`, `EP-M4`):

```gherkin
Feature: Scoped operation identity
  Scenario Outline: A different <component> is a different operation
    Given the identity tenant "acme", principal "user-17", operation "notes", target "note-42" with a fixed key
    When the <component> is changed to "<other>"
    Then the two identities are not equal
    And their canonical bytes differ
    And their digests differ

    Examples:
      | component | other    |
      | tenant    | globex   |
      | principal | user-18  |
      | operation | routes   |
      | target    | note-43  |

  Scenario: A different client key is a different operation
    Given two operation identities that differ only in the client key
    Then their digests differ

  Scenario: Text that looks like a delimiter cannot forge another identity
    Given principal "a" with target "b:c"
    And principal "a:b" with target "c"
    Then the two identities have different canonical bytes

  Scenario: An absent tenant differs from every named tenant
    Given an identity with no tenant
    And the same identity with tenant "acme"
    Then the two identities are not equal

  Scenario: A legacy record is adopted only with an explicit scope
    Given a legacy idempotency record for mutation type "notes"
    When it is adopted with the legacy global scope
    Then its identity differs from the same key adopted for principal "user-17"

  Scenario: An over-long segment is rejected
    When a text segment of 256 bytes is built
    Then building fails with a segment length error
```

Proposed `tests/features/request_fingerprint.feature`, bound from
`tests/request_fingerprint_bdd.rs` (`REQ-CONFLICT`, `REQ-PROFILE`,
`REQ-NORMALIZED`, `REQ-SENSITIVE`, `EP-M4`):

```gherkin
Feature: Versioned request fingerprints
  Scenario: Reordered object keys are the same request
    Given a fingerprinter using profile "sha256-canonical-json-v1" revision 1
    When the intent {"a":1,"b":2} and the intent {"b":2,"a":1} are fingerprinted for one identity
    Then the comparison is a match

  Scenario: A changed payload under the same identity conflicts
    Given a stored fingerprint for intent {"body":"hello"}
    When the intent {"body":"changed"} is fingerprinted for the same identity
    Then the comparison is a payload conflict

  Scenario: A profile upgrade does not bypass a stored record
    Given a stored fingerprint made with revision 1
    When the same intent is fingerprinted with revision 2
    Then the comparison is a profile mismatch
    And verifying with a normalizer that still supports revision 1 is a match

  Scenario: A retired profile fails closed
    Given a stored fingerprint made with revision 1
    When it is verified by a fingerprinter that no longer supports revision 1
    Then the verification is unverifiable
    And the verification is neither a match nor a payload conflict

  Scenario: A rotated key is a profile change
    Given a stored keyed fingerprint made with key identifier 1
    When the same intent is fingerprinted with key identifier 2
    Then the comparison is a profile mismatch

  Scenario: The same payload under another identity has another fingerprint
    Given one intent fingerprinted for two different principals
    Then the two digests differ

  Scenario: A legacy payload hash keeps its bytes
    Given a payload hash produced by canonicalize_and_hash
    When it is adapted to a request fingerprint
    Then the fingerprint has the legacy profile and the same 32 bytes
```

The runner is `rstest-bdd`, already configured. The command is
`cargo nextest run --test scoped_identity_bdd --test request_fingerprint_bdd`.

## Plan of work

### `EP-M0` feasibility probes (prototype, not committed)

The probes answer four questions before any production code is written. Nothing
from this milestone is committed except transcripts added to "Artefacts and
notes". Work in untracked scratch files inside the worktree and delete them
afterwards; do not build in `/tmp`.

1. Does the pinned Verus release install and verify a trivial proof here?
   Create `tools/verus/VERSION` with `0.2026.12.20.7c69201` and
   `tools/verus/SHA256SUMS` from the downloaded archive (owner action; see
   "Owner decisions"), run `prover-tools verus install --repo-root .`, and
   verify a ten-line file proving `L-FRAME-PREFIX` for a fixed tag. Go if it
   verifies; otherwise escalate.
2. Is the Kani bridge tractable? Write a scratch `encode_fields` over
   `&[(u8, &[u8])]` into a `Vec<u8>` and the 2-by-2 harness. Run it under
   `systemd-run --user --scope -p MemoryMax=8G timeout --kill-after=30s 20m`.
   Go if it completes; otherwise record peak memory and time and adopt the D9
   fallback.
3. Does `hmac 0.13.0` build against `sha2 0.11`? Check with
   `cargo tree -i digest` after a scratch edit. Go if one `digest 0.11`
   satisfies both.
4. Which `serde_json` features are active? Record
   `cargo tree -e features -i serde_json`. At `f535f24` only `default` and
   `std` are enabled.

### `EP-M1` scoped identity and canonical encoding

Assigned: `REQ-SCOPE`, `REQ-ENCODING` (executable part), `GAP-NO-SCOPE`, D1,
D2, D11.

Add `googletest = "0.15.0"` and `pretty_assertions = "1.4.1"` to
`[dev-dependencies]` in `Cargo.toml`.

Create `src/idempotency/identity/` with four files, each under 400 lines and
each opening with a `//!` comment:

- `segment.rs`: `IdentitySegment` and `IdentitySegmentError`.
- `encoding.rs`: the private field encoder, `encode_fields`, with tag
  constants and the encoding version. This is the kernel the proof models; it
  takes field slices and returns bytes and knows nothing about identities.
- `digest.rs`: `OperationIdentityDigest`.
- `mod.rs`: `OperationScope`, `OperationTarget`, `OperationTargetError`,
  `OperationIdentity`, and the mapping from an identity to its field list.

Declare the module in `src/idempotency/mod.rs` and extend the re-exports there
and in `src/lib.rs`.

Red: write the unit tests first, in each file's `#[cfg(test)] mod tests`, using
`rstest` cases, `googletest` matchers, and `pretty_assertions`. Start with the
delimiter-forgery case and the single-slot difference table. They fail to
compile for missing symbols; then, with stub bodies, fail on assertions. Green:
implement. Refactor: extract helpers to satisfy C9.

Then add the `proptest` properties beside the code and
`tests/scoped_identity_vectors_tests.rs` with `insta` snapshots of canonical
bytes and digests for a fixed vector set. The snapshot is marked provisional in
its description until `EP-M2` passes, because a proof failure could still force
a format change.

### `EP-M2` encoding proof and bounded bridge

Assigned: `REQ-ENCODING` (proof), `GAP-NO-PROOF-TOOLING`, D7, D9.

Tooling on-ramp, following the `verus` and `kani` skills' project on-ramp
references:

- `tools/verus/VERSION`, `tools/verus/SHA256SUMS`, `tools/kani/VERSION`
  (`0.68.0`).
- `Cargo.toml`: add
  `unexpected_cfgs = { level = "warn", check-cfg = ["cfg(kani)"] }` under
  `[lints.rust]`.
- `Netsukefile`: add actions `verus` (runs
  `prover-tools verus run --repo-root . --proof-file verus/operation_identity_encoding.rs`),
  `kani` (runs `prover-tools kani check-version --repo-root .` then
  `cargo kani --harness verify_encode_fields_injective_2x2 --exact`), and
  `formal` depending on both. They are not dependencies of `all`, `lint`, or
  `test`.
- `.gitignore`: ignore `.verus/` if the installer places it in the tree.

Proof. Create `verus/operation_identity_encoding.rs` with the spec functions
`be64`, `frame`, `encode`, and `fields`, then the lemmas in the order of the
verification plan. Write the top-level theorem first and observe it fail; add
supporting lemmas until it verifies. The lemma list in this plan is a
hypothesis about structure, not a commitment: record any change in "Decision
log". Run the negative control and revert it.

Bridge. Add the `#[cfg(kani)]` harness and its covers to
`src/idempotency/identity/encoding.rs`, run it, run the mutation control, and
restore.

Format freeze: when both pass, remove "provisional" from the snapshot
description. From this commit the version 1 byte format is fixed.

### `EP-M3` versioned request fingerprints and legacy adapters

Assigned: `REQ-CONFLICT`, `REQ-PROFILE`, `REQ-NORMALIZED`, `REQ-SENSITIVE`,
`REQ-LEGACY`, `REQ-ADAPTERS`, `GAP-NO-PROFILE`, D3, D4, D5, D6, D8.

First, before touching anything else, add
`tests/idempotency_api_preservation_tests.rs` and its snapshots and confirm
they pass on the unchanged legacy code. This captures the baseline.

Add `hmac = "0.13.0"` to `[dependencies]` if authorized.

Make `canonicalize` in `src/idempotency/payload.rs` reachable inside the crate
as
`pub(crate) fn canonical_json_bytes(&Value) -> Result<Vec<u8>,
PayloadHashError>`
and have `canonicalize_and_hash` call it, so there is one canonicalizer. Its
output must not change.

Create `src/idempotency/fingerprint/`:

- `profile.rs`: `FingerprintAlgorithm`, `IntentRevision`, `FingerprintKeyId`,
  `FingerprintProfile`, `FingerprintProfileError`, with `Display`, `FromStr`,
  and string serde.
- `key.rs`: `FingerprintKey` and `FingerprintKeyError`.
- `mod.rs`: `RequestFingerprint`, `FingerprintComparison`,
  `FingerprintVerification`, `RequestFingerprinter`, `FingerprintError`.
- `legacy.rs`: `RequestFingerprint::from_legacy_payload_hash`,
  `OperationIdentity::adopt_legacy`, and `OperationScope::legacy_global`.
- `self_test.rs`: `fingerprint_self_test` and its built-in vectors.

Red, green, refactor as in `EP-M1`: comparison truth table first, then
determinism and conflict properties, then keyed cases, then legacy vectors.

### `EP-M4` behavioural, Actix boundary, and compile-time contracts

Assigned: `REQ-DOMAIN`, `REQ-ADAPTERS`, behavioural evidence for `REQ-SCOPE`,
`REQ-CONFLICT`, `REQ-PROFILE`.

- Add the two feature files and their `*_bdd.rs` bindings from "Suggested BDD
  features".
- Add `tests/scoped_identity_actix_tests.rs`: an `actix_web::test` service
  whose handler calls the existing `extract_idempotency_key`, builds an
  `OperationIdentity` from a principal taken from a test-only request
  extension, fingerprints the JSON body, and consults a test-local
  `HashMap<OperationIdentityDigest, RequestFingerprint>`. Assert that two
  principals with one key both succeed, that a repeat with the same body is
  recognized, and that a repeat with a changed body is reported as a conflict.
  The map is test scaffolding, not a published store; status codes are chosen
  by the test and are not a contract.
- Add `tests/idempotency_domain_boundary_tests.rs` for `INV-NO-ACTIX`.
- Add `compile_fail` doctests: constructing `OperationIdentity` by struct
  literal, serializing `FingerprintKey`, and formatting `FingerprintKey` with
  `Display`.
- Add a compile-time `Send + Sync` assertion for the new public types in a
  unit test.

### `EP-M5` documentation, ADR record, proof workflow, and roadmap closure

- `docs/adrs/adr-0003-mutation-recovery-and-replay.md`: add a section
  "Decisions recorded for task 3.1.1" stating D1 to D6 with the alternatives
  considered, and strike the first outstanding decision and the
  fingerprint-profile half of the fourth. The ADR's overall status stays
  "Proposed" because 3.1.2 and 3.1.3 questions remain open.
- `docs/shared-mutation-contract-design.md`: in "Scoped operation identity",
  replace "Concrete wrappers and generic parameters remain open under ADR 0003"
  with the chosen representation; add the byte layout, the profile model, a
  subsection "Fingerprint storage and threat model", and a short subsection
  recording that the encoding shape was chosen to make the injectivity proof a
  prefix argument. Update "Status and scope" to say which part is now
  implemented.
- `docs/users-guide.md`: new section "Scoped operation identity and request
  fingerprints" with tested examples for building an identity, fingerprinting,
  handling the three comparison outcomes, upgrading a profile, using a keyed
  profile, adopting legacy records, and calling `fingerprint_self_test`. State
  plainly that the canonical JSON is not RFC 8785.
- `docs/developers-guide.md`: module internals, the reuse policy (the field
  encoder is the only place that concatenates identity components; new callers
  extend the field list and the model together), the proof and harness
  inventory with bounds and what each does not cover, the new Netsuke actions,
  and the two new testing dependencies. Replace the "not implemented yet"
  sentence for this part of "Planned mutation and HTTP extensions".
- `docs/repository-layout.md`: `verus/` and `tools/`.
- `docs/contents.md`: add this ExecPlan.
- `.github/workflows/proofs.yml`: a workflow on `workflow_dispatch` and a
  weekly schedule that installs `prover-tools` and runs `netsuke build formal`.
  If `netsuke build test-workflow-contracts` rejects it and the fix is not a
  one-line conformance change, drop the file and open a follow-up issue instead.
- `docs/roadmap.md`: tick 3.1.1 last, after every gate and proof passes.

Search for stale claims with the codegraph documentation search for "not
implemented yet", "remain open under ADR 0003", and "no principal or target
scope", excluding `docs/execplans/`.

## Milestones and plateaus

- `EP-M0`. Outcome: four go or no-go answers recorded; tree unchanged.
  Acceptance: transcripts in "Artefacts and notes". Recovery: delete scratch
  files. Remaining gaps: everything. Compatibility decision: none.
- `EP-M1`. Outcome: identities can be built, compared, encoded, and digested.
  Requirements: `REQ-SCOPE`, executable `REQ-ENCODING`. Acceptance: unit and
  property tests and vector snapshots pass; all three gates pass. Conformance
  check: slots match D1; no Actix import; no serde on identity; no new
  dependency beyond the two test crates; format marked provisional; trace links
  current. Recovery: revert the milestone commits; nothing persists. Remaining
  gaps: proof, fingerprints. Compatibility decision: none.
- `EP-M2`. Outcome: encoding injectivity proved on the model and checked on
  the code within bounds; version 1 format frozen. Requirements: `REQ-ENCODING`,
  `GAP-NO-PROOF-TOOLING`. Acceptance: `netsuke build verus` and
  `netsuke build kani` succeed; negative and mutation controls recorded.
  Conformance check: no trusted shortcuts; model matches the layout in this
  plan; new actions are outside `all`; trace links current. Recovery: if the
  proof forces a format change, change `encoding.rs` and regenerate the
  provisional snapshots in the same commit. Remaining gaps: fingerprints.
  Compatibility decision: none.
- `EP-M3`. Outcome: fingerprints with profiles, keyed profile, legacy
  adapters, and self-test. Requirements: `REQ-CONFLICT`, `REQ-PROFILE`,
  `REQ-NORMALIZED`, `REQ-SENSITIVE`, `REQ-LEGACY`, `REQ-ADAPTERS`. Acceptance:
  preservation tests pass before and after; unit and property tests pass; gates
  pass. Conformance check: `canonicalize_and_hash` output unchanged; only
  `hmac` added and only if authorized; no persisted record struct; trace links
  current. Recovery: revert; the legacy surface is untouched by construction.
  Remaining gaps: behavioural and boundary tests. Compatibility decision:
  Wildside's stored 32-byte hashes and Corbusier's pinned use of existing
  functions require the legacy profile and unchanged signatures.
- `EP-M4`. Outcome: behaviour proved at the public boundary and through
  Actix. Requirements: `REQ-DOMAIN`, behavioural evidence. Acceptance: both BDD
  suites, the Actix test, the boundary test, and doctests pass; gates pass.
  Recovery: tests only; revert freely. Remaining gaps: documentation.
  Compatibility decision: none.
- `EP-M5`. Outcome: decisions recorded, guides current, roadmap ticked.
  Requirements: `REQ-ADR`, `GAP-NO-GUIDE`. Acceptance: all gates including
  `markdownlint`, `nixie`, and `spelling` pass; documentation examples pass.
  Conformance check: ADR 0003 records each decision with alternatives; design
  and guides agree with code; no completed ExecPlan edited. Recovery: revert
  documentation commits. Remaining gaps: none within 3.1.1. Compatibility
  decision: none.

## Concrete steps

All commands run from the repository root. Use `set -o pipefail` so a failed
gate cannot pass through `tee`. Log names follow
`/tmp/$ACTION-$(get-project)-$(git branch --show-current).out`.

Focused commands:

```plaintext
EP-M1 red:   cargo nextest run idempotency::identity
             -> compile error for missing `IdentitySegment`, then, with stubs,
                assertion failures in the single-slot table
EP-M1 green: cargo nextest run idempotency::identity
             cargo nextest run --test scoped_identity_vectors_tests
             -> all pass
EP-M2 red:   netsuke build verus
             -> top-level theorem reported as not verified
EP-M2 green: netsuke build verus  -> "verification results:: N verified, 0 errors"
             netsuke build kani   -> "VERIFICATION:- SUCCESSFUL", covers SATISFIED
EP-M3 base:  cargo nextest run --test idempotency_api_preservation_tests
             -> passes on unchanged code
EP-M3 red:   cargo nextest run idempotency::fingerprint -> failures as above
EP-M3 green: cargo nextest run idempotency::fingerprint -> all pass
EP-M4:       cargo nextest run --test scoped_identity_bdd \
               --test request_fingerprint_bdd --test scoped_identity_actix_tests \
               --test idempotency_domain_boundary_tests
             cargo test --doc --workspace --all-features
```

Repository gates, in order, at the end of every milestone that changes code:

```bash
set -o pipefail
P=$(get-project); B=$(git branch --show-current)
netsuke build check-fmt 2>&1 | tee "/tmp/check-fmt-$P-$B.out"
netsuke build lint      2>&1 | tee "/tmp/lint-$P-$B.out"
netsuke build test      2>&1 | tee "/tmp/test-$P-$B.out"
```

Additional gates in `EP-M5` and whenever Markdown changes:

```bash
netsuke build fmt
netsuke build markdownlint 2>&1 | tee "/tmp/markdownlint-$P-$B.out"
netsuke build nixie        2>&1 | tee "/tmp/nixie-$P-$B.out"
netsuke build spelling     2>&1 | tee "/tmp/spelling-$P-$B.out"
```

Proof checks, separate from the ordinary gates and needing network access for
the first install:

```bash
prover-tools verus install --repo-root .
prover-tools kani install --repo-root .
netsuke build verus 2>&1 | tee "/tmp/verus-$P-$B.out"
netsuke build kani  2>&1 | tee "/tmp/kani-$P-$B.out"
```

Rust gates queue behind the host's shared compile-admission pool; a waiting
build is not a failure. Run gates sequentially, never in parallel for this
worktree.

Commit after each coherent step. End checkpoint commit messages with
`[skip ci]`; omit it from the commit that completes a milestone so pull-request
CI runs once per milestone.

## Validation and acceptance

The work is done when a reader can observe all of the following.

- Running `netsuke build test` passes, and these tests exist, failed before
  their implementation, and pass after: the single-slot isolation table and
  delimiter-forgery case in `idempotency::identity`; the comparison truth table
  in `idempotency::fingerprint`; both behavioural suites; the Actix boundary
  test.
- `tests/idempotency_api_preservation_tests.rs` passed on `f535f24` code and
  still passes, showing `canonicalize_and_hash` and every legacy serialized
  form are unchanged.
- `netsuke build verus` verifies `L-BE64-INJECTIVE`, `L-FRAME-PREFIX`,
  `L-FIELDS-INJECTIVE`, and `L-IDENTITY-FIELDS` with zero errors and no trusted
  shortcuts, and the recorded negative control failed as predicted.
- `netsuke build kani` succeeds with all covers satisfied and the recorded
  mutation control failed as predicted, or the D9 fallback is recorded with
  measurements and an issue link.
- `netsuke build check-fmt`, `netsuke build lint`, `netsuke build markdownlint`,
  `netsuke build nixie`, and `netsuke build spelling` pass.
- ADR 0003, the design document, the users' guide, and the developers' guide
  describe what the code does, and roadmap 3.1.1 is ticked.

Quality criteria:

- Tests: all of the above; no ignored tests; property regression files
  committed.
- Verification: every obligation in "Methods per obligation" discharged or
  explicitly recorded as fallen back with its residual gap.
- Lint: zero warnings from Clippy, rustdoc, and Whitaker.
- Performance: no threshold. Encoding and hashing are linear in input size;
  no benchmark is added.
- Security: the threat model in the design document is reviewed by the owner;
  no key material appears in any snapshot, log, or `Debug` output.

Checks only the owner or a human can make are listed under "Owner decisions".

## Idempotence and recovery

Every step is additive and can be repeated. Tests and gates are safe to rerun.
`prover-tools` installs are idempotent. Snapshot changes are reviewed with
`cargo insta review`, never accepted blindly. If a milestone fails its gates
after three attempts, stop, record the state in "Progress", and escalate.
Rolling back is `git revert` of the milestone's commits; before any consumer
adopts a revision containing this work, no stored data depends on the new
formats. After `EP-M2`'s format freeze, a change to the version 1 layout is not
a fix: it needs a new encoding version and an entry in "Decision log".

## Artefacts and notes

Reconnaissance observations at `f535f24`, 2026-12-25:

```plaintext
$ cargo tree -e features -i serde_json | head -2
serde_json v1.0.154
├── serde_json feature "default"

$ grep -A1 'name = "digest"' Cargo.lock   # two versions already present
version = "0.10.7"
version = "0.11.3"

$ command -v prover-tools cargo-kani verus
/home/leynos/.local/bin/prover-tools
/home/leynos/.cargo/bin/cargo-kani
(verus not installed)

Latest stable Verus release: 0.2026.12.20.7c69201
Kani installed: 0.67.0, 0.68.0; latest upstream 0.69.0
```

Consumer scope shapes surveyed:

```plaintext
Wildside    idempotency_keys PRIMARY KEY (key, user_id, mutation_type)
            payload_hash BYTEA (32 bytes, SHA-256 of sorted compact JSON)
Corbusier   hook_executions UNIQUE (tenant_id, trigger_context_id, hook_id)
            task routes: extract_idempotency_key, key discarded
Mornington  design 4.2: record ID is a versioned digest of actor, operation,
            target and key; canonical request fingerprint stored in the record
```

Probe, red, green, and control transcripts are added here as milestones
complete.

## Interfaces and dependencies

Dependencies. Development: `googletest = "0.15.0"`,
`pretty_assertions = "1.4.1"` (authorized). Runtime: `hmac = "0.13.0"`
(proposed; needs authorization). Existing crates reused: `sha2`, `hex`, `uuid`,
`serde`, `serde_json`, `thiserror`. No others.

Reuse policy. `MutationType` is reused as the operation slot; no parallel
operation-name type is created. `IdempotencyKey` is reused as the key slot. The
canonical JSON routine in `payload.rs` is the only JSON canonicalizer.
`encode_fields` is the only code that concatenates identity or fingerprint
components; it is private to `src/idempotency/`, and any new composite that
needs unambiguous bytes must go through it and extend the Verus model in the
same change. Consumers call the public constructors and never assemble bytes
themselves.

The following public items must exist at the end of `EP-M3`, re-exported from
`actix_v2a`. Names may be refined only through "Decision log".

```rust
// src/idempotency/identity/segment.rs
pub struct IdentitySegment { /* private */ }
impl IdentitySegment {
    pub const MAX_TEXT_BYTES: usize = 255;
    pub fn from_uuid(value: Uuid) -> Self;
    pub fn from_text(value: impl AsRef<str>) -> Result<Self, IdentitySegmentError>;
}
pub enum IdentitySegmentError { Empty, TooLong { max: usize, actual: usize } }

// src/idempotency/identity/mod.rs
pub struct OperationScope { /* private */ }
impl OperationScope {
    pub fn tenant(tenant: IdentitySegment) -> Self;
    pub fn principal(principal: IdentitySegment) -> Self;
    pub fn tenant_and_principal(tenant: IdentitySegment, principal: IdentitySegment) -> Self;
    pub fn legacy_global() -> Self;
    pub fn tenant_segment(&self) -> Option<&IdentitySegment>;
    pub fn principal_segment(&self) -> Option<&IdentitySegment>;
}

pub struct OperationTarget { /* private */ }
impl OperationTarget {
    pub const MAX_SEGMENTS: usize = 8;
    pub fn unspecified() -> Self;
    pub fn collection(segment: IdentitySegment) -> Self;
    pub fn resource(segment: IdentitySegment) -> Self;
    pub fn path(segments: Vec<IdentitySegment>) -> Result<Self, OperationTargetError>;
    pub fn segments(&self) -> &[IdentitySegment];
}
pub enum OperationTargetError { TooManySegments { max: usize, actual: usize } }

pub struct OperationIdentity { /* private */ }
impl OperationIdentity {
    pub fn new(
        scope: OperationScope,
        operation: MutationType,
        target: OperationTarget,
        key: IdempotencyKey,
    ) -> Self;
    pub fn scope(&self) -> &OperationScope;
    pub fn operation(&self) -> &MutationType;
    pub fn target(&self) -> &OperationTarget;
    pub fn key(&self) -> &IdempotencyKey;
    pub fn canonical_bytes(&self) -> Vec<u8>;
    pub fn digest(&self) -> OperationIdentityDigest;
    pub fn adopt_legacy(
        record: &IdempotencyRecord,
        scope: OperationScope,
        target: OperationTarget,
    ) -> Self;
}

// src/idempotency/identity/digest.rs
pub struct OperationIdentityDigest([u8; 32]); // serde: lowercase hex string
impl OperationIdentityDigest {
    pub const fn as_bytes(&self) -> &[u8; 32];
    pub fn to_hex(&self) -> String;
    pub fn from_hex(value: &str) -> Result<Self, OperationIdentityDigestError>;
}

// src/idempotency/fingerprint/profile.rs
#[non_exhaustive]
pub enum FingerprintAlgorithm {
    LegacySha256CanonicalJson,
    Sha256CanonicalJsonV1,
    HmacSha256CanonicalJsonV1,
}
pub struct IntentRevision(u16);
pub struct FingerprintKeyId(u16);
pub struct FingerprintProfile { /* private */ } // serde and Display: text form
impl FingerprintProfile {
    pub fn legacy() -> Self;
    pub fn sha256_v1(revision: u16) -> Self;
    pub fn hmac_sha256_v1(revision: u16, key_id: u16) -> Self;
    pub fn algorithm(&self) -> FingerprintAlgorithm;
    pub fn revision(&self) -> IntentRevision;
    pub fn key_id(&self) -> Option<FingerprintKeyId>;
}

// src/idempotency/fingerprint/key.rs
pub struct FingerprintKey { /* private; Debug redacted; no Display, no serde */ }
impl FingerprintKey {
    pub const MIN_BYTES: usize = 32;
    pub fn new(id: FingerprintKeyId, material: &[u8]) -> Result<Self, FingerprintKeyError>;
}

// src/idempotency/fingerprint/mod.rs
pub struct RequestFingerprint { /* private */ } // serde: {"profile": text, "digest": hex}
impl RequestFingerprint {
    pub fn from_parts(profile: FingerprintProfile, digest: [u8; 32]) -> Self;
    pub fn from_legacy_payload_hash(hash: &PayloadHash) -> Self;
    pub fn profile(&self) -> &FingerprintProfile;
    pub fn digest(&self) -> &[u8; 32];
    pub fn compare(&self, incoming: &Self) -> FingerprintComparison;
}
pub enum FingerprintComparison {
    Match,
    PayloadConflict,
    ProfileMismatch { stored: FingerprintProfile, incoming: FingerprintProfile },
}
pub enum FingerprintVerification { Match, PayloadConflict, Unverifiable }

pub struct RequestFingerprinter { /* private */ }
impl RequestFingerprinter {
    pub fn unkeyed(profile: FingerprintProfile) -> Self;
    pub fn keyed(profile: FingerprintProfile, key: FingerprintKey) -> Result<Self, FingerprintError>;
    pub fn with_retired(self, other: RequestFingerprinter) -> Self;
    pub fn fingerprint(
        &self,
        identity: &OperationIdentity,
        intent: &serde_json::Value,
    ) -> Result<RequestFingerprint, FingerprintError>;
    pub fn verify<F>(
        &self,
        stored: &RequestFingerprint,
        identity: &OperationIdentity,
        intent_for: F,
    ) -> Result<FingerprintVerification, FingerprintError>
    where
        F: FnOnce(IntentRevision) -> Option<serde_json::Value>;
}

// src/idempotency/fingerprint/self_test.rs
pub fn fingerprint_self_test() -> Result<(), FingerprintSelfTestError>;
```

Error enums derive `thiserror::Error`, `Debug`, `Clone`, `PartialEq`, and `Eq`,
carry no payload bytes, key material, or raw segment text, and stay small.
`Debug` for `RequestFingerprint` and `OperationIdentityDigest` prints the
profile and a short digest prefix only.

The canonical text form of a profile is one of `legacy-sha256-canonical-json`,
`sha256-canonical-json-v1;r=<revision>`, or
`hmac-sha256-canonical-json-v1;r=<revision>;k=<key id>`, with decimal numbers
and no leading zeros. Parsing rejects anything else.

## Owner decisions

These need the owner and cannot be settled by the implementer.

1. Approve this plan, or request changes. Expected result: a reply stating
   approval; the status line then becomes `APPROVED`.
2. Authorize the runtime dependency `hmac = "0.13.0"`, or choose the D5
   fallback and accept that the threat-model bullet is only partly discharged.
3. Accept decisions D1 to D6 as the resolution of ADR 0003's identity and
   fingerprint questions. ADR 0003 stays "Proposed" overall.
4. Provide or confirm the Verus pin. Action: download
   `verus-0.2026.12.20.7c69201-x86-linux.zip` from the Verus releases page, run
   `sha256sum` on it, and confirm the digest to be committed in
   `tools/verus/SHA256SUMS`. Expected result:
   `prover-tools verus install --repo-root .` exits 0. Upstream publishes no
   checksum, so this is trust on first use and is the owner's call.
5. Decide whether the scheduled proof workflow in `EP-M5` is wanted in this
   change or as a follow-up.
6. Review the threat model text added to the design document in `EP-M5`
   before the roadmap item is ticked.

## Revision note

- 2026-12-25: initial draft from reconnaissance at `f535f24`, a survey of
  Wildside, Corbusier, and Mornington, and prior-art research. No
  implementation has started.
