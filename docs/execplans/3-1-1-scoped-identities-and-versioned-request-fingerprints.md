# 3.1.1 Implement scoped identities and versioned request fingerprints

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: APPROVED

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
happen to send the same key therefore look like the same operation. The hash
also carries no marker of which hashing rules produced it, so changing those
rules later would silently make every stored hash meaningless.

After this change a consumer can write the following, and nothing else in the
crate needs to know about its database or its user model.

```rust
use actix_v2a::{
    FingerprintComparison, IdempotencyKey, IdentitySegment, IntentRevision,
    MutationType, OperationIdentity, OperationScope, OperationTarget,
    RequestFingerprinter,
};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let key = IdempotencyKey::new("8e03978e-40d5-43e8-bc93-6894a57f9324")?;
    let scope = OperationScope::principal(IdentitySegment::from_text("user-17")?);
    let identity = OperationIdentity::new(
        scope,
        MutationType::new("notes")?,
        OperationTarget::of(IdentitySegment::from_text("note-42")?),
        key,
    );

    let fingerprinter = RequestFingerprinter::sha256_v1(IntentRevision::new(1));
    let stored = fingerprinter.fingerprint(&identity, &json!({"body": "hello"}))?;
    let retry = fingerprinter.fingerprint(&identity, &json!({"body": "changed"}))?;

    match stored.compare(&retry) {
        FingerprintComparison::Match => println!("same request: replay"),
        FingerprintComparison::PayloadConflict => println!("same key, new payload: reject"),
        FingerprintComparison::ProfileMismatch { .. } => println!("recompute or refuse"),
    }
    Ok(())
}
```

Three things become observable. First, two identities that differ in tenant,
principal, operation, target, or key never compare equal and never produce the
same canonical bytes, so one user's stored result cannot answer another user's
request. Second, a changed payload under the same identity is reported as a
conflict, not as a new operation. Third, a fingerprint made under one set of
hashing rules is never silently treated as matching, conflicting with, or
absent relative to a fingerprint made under different rules: the caller is told
the profiles differ and must recompute or refuse.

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
  import `actix_web`, `utoipa`, or any I/O, clock, environment, or database
  type. `src/idempotency/http.rs` remains the only Actix-facing file in
  `src/idempotency/`.
- C4. The library reads no environment variable and installs no global
  recorder or subscriber. Fingerprint key material is injected by the caller as
  a value.
- C5. The payload fingerprint is associated data and never part of the
  uniqueness key (design section "Scoped operation identity").
- C6. No record written without scope may be reinterpreted as scoped by
  default. Every bridge from an existing type to a new type is an explicitly
  named function, and legacy scope is marked in the encoding (decision D6).
- C7. No `assume`, `admit`, `#[verifier::external_body]`, or equivalent trusted
  shortcut may be added to make a proof pass. An unproved statement stays in
  this plan as unproved.
- C8. Repository rules in `AGENTS.md` apply: no file over 400 lines; module
  `//!` comments; Rustdoc with examples on public APIs; no `unwrap` or `expect`
  outside tests; every `assert!`, `assert_eq!`, and `assert_ne!` carries a
  diagnostic message; en-GB-oxendict spelling; caret dependency requirements.
- C9. Lints are not silenced, with one pre-authorized exception (decision
  D13): at most two item-scoped `#[expect(..., reason = "...")]` attributes on
  the single length-prefix helper in `src/idempotency/identity/encoding.rs`.
  Any other suppression stops the work. Clippy thresholds in `clippy.toml`
  apply: at most 4 function arguments, 70 lines per function, nesting depth 4.
  Whitaker cognitive complexity is capped at 9 by `dylint.toml`.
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
  struct; any change to Wildside, Corbusier, or Mornington; broadening accepted
  key syntax beyond UUID; multi-segment targets; a public constructor for a
  non-legacy unscoped identity.

## Tolerances (exception triggers)

Comparison base is `origin/main` at `f535f24`. Count with the following
commands from the repository root. Every count excludes ExecPlan files,
including this one.

```bash
git diff --numstat origin/main...HEAD -- . ':(exclude)docs/execplans' \
  ':(exclude)tests/snapshots' ':(exclude)src/**/snapshots' \
  ':(exclude)Cargo.lock' ':(exclude)typos.toml'
git diff --name-only origin/main...HEAD -- . ':(exclude)docs/execplans' | wc -l
```

Each limit measures net lines (additions minus deletions). Classification is by
whole file. Code is `src/**`, `tests/**/*.rs`, `tests/features/**`, and
`verus/**`. Configuration is `Cargo.toml`, `Netsukefile`, `tools/**`,
`.github/**`, `.gitignore`, and `typos.local.toml`. Documentation is `docs/**`
other than `docs/execplans/**`, plus `AGENTS.md`. Generated files are excluded
from every count: `Cargo.lock`, `typos.toml`, and `insta` snapshot files.

- Files: more than 46 changed non-ExecPlan files stops the work.
- Code: more than 3,300 net lines stops the work.
- Configuration: more than 220 net lines stops the work.
- Documentation: more than 750 net lines stops the work.
- Interface: any public item beyond those named in "Interfaces and
  dependencies", or any change to an existing public item, stops the work.
- Dependencies: any dependency beyond C11 stops the work.
- Architecture: needing a store trait, a persisted record struct, a Cargo
  feature flag, or an Actix type in the new modules stops the work.
- Proof: stop and escalate with measurements, without weakening any
  statement, if any single Verus proof function needs more than the default
  resource limit after it has been split into helper lemmas twice, or if
  `netsuke build verus` takes more than 5 minutes of wall time, or if
  `L-FIELDS-INJECTIVE` or `L-BE64-INJECTIVE` is still unverified after two
  working days of proof effort.
- Workflow: if `.github/workflows/proofs.yml` cannot satisfy the in-repository
  workflow contract tests within the configuration budget, stop and escalate.
  Do not drop the workflow silently.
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
measured line counts, so this estimate is built bottom-up: about 1,050 lines of
production code with Rustdoc and inline unit tests, about 1,300 lines of
integration, behavioural, property, and contract tests, and about 450 lines of
Verus proof, which is 2,800 lines plus 18 per cent contingency. Configuration
is larger than usual because it adds prover pins, two Netsuke actions, and a
workflow. The task is larger than earlier slices because it adds the
repository's first formal proof. If the code limit is approached before
`EP-M3`, treat that as evidence the decomposition is wrong and escalate.

## Risks

- Risk: a consumer builds with a `serde_json` Cargo feature that changes how
  numbers are parsed or stored (`arbitrary_precision`, `float_roundtrip`) or
  how objects are ordered (`preserve_order`), or upgrades `serde_json` to a
  release that formats floats differently. Cargo unifies features across a
  consumer's dependency graph and consumers hold their own lockfiles, so this
  crate cannot prevent either. Severity: high. Likelihood: low. Mitigation:
  `fingerprint_self_test` (decision D8) parses its vectors from raw JSON text,
  including numbers and unsorted keys, so it detects all of these in the
  consumer's own build; the users' guide tells consumers to call it from a
  test; roadmap 3.2.1's harness can call it too.
- Risk: two JSON bodies that `serde_json` parses to the same value (for
  example two integers above `u64::MAX` that round to one `f64`) fingerprint as
  a match. Severity: low. Likelihood: low. Mitigation: this is correct by
  definition, because the fingerprint covers intent as the application parsed
  it, and the application would act on the same value. Documented in the users'
  guide with the advice to carry large numbers as strings.
- Risk: a consumer maps identifiers inconsistently between call sites
  (different letter case, a changed tenant mapping), producing two identities
  for one real operation and so a duplicate execution. Severity: medium.
  Likelihood: low. Mitigation: segments are byte-exact and documented as such;
  a UUID has one spelling through `from_uuid`; there is one representation per
  segment (decision D1). This failure never returns another user's result.
- Risk: Verus proof effort, especially the big-endian length lemma, exceeds
  the estimate. Severity: medium. Likelihood: medium. Mitigation: `EP-M0` proves
  `L-BE64-INJECTIVE` and `L-FRAME-PREFIX` first; the proof tolerance stops the
  work before it sprawls.
- Risk: the proof covers a model, and a later edit to the production encoder
  drifts from it. Severity: high. Likelihood: low. Mitigation: a decode
  round-trip property test on the production encoder, boundary-length vectors,
  a drift-detecting contract test, and a proof workflow that runs on pull
  requests touching the encoder or the model (decision D9).
- Risk: the owner declines the `hmac` dependency.
  Severity: medium. Likelihood: low. Mitigation: decision D5 records the
  fallback and its cost.
- Risk: the Verus release archive has no upstream checksum, so the first pin
  is trust on first use. Severity: low. Likelihood: certain. Mitigation: the
  owner confirms the digest (see "Owner decisions"); `tools/verus/README.md`
  records how the pin was obtained.
- Risk: Wildside's local copy of the hashing algorithm differs subtly from
  this crate's `canonicalize_and_hash`, so legacy fingerprints would not match
  its stored rows. Severity: medium. Likelihood: low. Mitigation: the legacy
  profile is byte-identical to this crate's existing function and pinned by a
  golden vector; Wildside's adoption task must check that vector against one of
  its own rows. That check is a consumer task and is out of scope here.
- Risk: the 1,024-byte segment cap is too small for a consumer identifier.
  Severity: low. Likelihood: low. Mitigation: the cap is not part of the byte
  format, so it can be raised later without changing stored identities.

## Progress

- [x] (2026-12-25 02:28Z) Reconnaissance, consumer survey, prior-art research,
  and initial draft completed.
- [x] (2026-12-25 03:20Z) Design review by a three-reviewer expert panel
  applied; see "Revision note".
- [x] (2026-12-29) Owner approved the plan, HMAC dependency, D1–D6,
  D14 and Verus under D7. See "Owner decisions" for remaining gates.
- [x] (2026-12-29) `EP-M0` feasibility probes recorded. Proceed to `EP-M1`.
- [ ] `EP-M1` preservation baseline, scoped identity, and canonical encoding.
- [ ] `EP-M2` encoding proof and model-to-code evidence.
- [ ] `EP-M3` fingerprint profiles, comparison, and unkeyed fingerprints.
- [ ] `EP-M4` keyed fingerprints, legacy adapter, self-test, and Actix
  boundary.
- [ ] `EP-M5` documentation, ADR record, proof workflow, and roadmap closure.

## Surprises & discoveries

- Observation: the repository has no `Makefile`. The task brief names
  `make check-fmt`, `make lint`, and `make test`. Evidence:
  `docs/developers-guide.md` states "There is no `Makefile`; run every gate
  through `netsuke build <action>`." Impact: this plan uses
  `netsuke build check-fmt`, `netsuke build lint`, and `netsuke build test`,
  which run the commands the brief intends.
- Observation: `Cargo.toml` has no `[features]` table, so "the idempotency
  feature" in ADR 0002 means a module, not a Cargo feature. Evidence:
  `Cargo.toml` at `f535f24`. Impact: no feature flag is introduced;
  `--all-features` enables nothing.
- Observation: no Kani or Verus tooling exists in the tree, and `googletest`
  and `pretty_assertions` are not yet dependencies. Evidence: no `tools/`,
  `verus/`, or `cfg(kani)`; `Cargo.toml` development dependencies. Impact:
  `EP-M2` carries the Verus on-ramp; `EP-M1` adds the test crates.
- Observation: `Cargo.toml` denies the Clippy lints `big_endian_bytes`,
  `cast_possible_truncation`, `indexing_slicing`, and `integer_division`.
  Evidence: `Cargo.toml` `[lints.clippy]`. Impact: the natural way to write an
  eight-byte big-endian length is denied; decision D13 pre-authorizes one
  narrow expectation.
- Observation: `serde_json` stores objects in a sorted map unless a build
  enables `preserve_order`, so in this crate's own test build the key sort in
  `canonicalize` never changes anything. Evidence:
  `cargo tree -e features -i serde_json` shows only default features. Impact: a
  "skip the sort" fault cannot be caught by this crate's tests; see
  `INV-DETERMINISTIC` in the verification plan.
- Observation: `IdempotencyKey::new` always stores the canonical lowercase
  hyphenated spelling, so two spellings of one UUID are equal keys. Evidence:
  `src/idempotency/key.rs`, `from_str`. Impact: key equality agrees with the
  16-byte encoding; no change needed.
- Observation: `PayloadHash` serializes as a JSON array of 32 integers, and
  `IdempotencyLookupResult::classify` compares hashes only. Evidence:
  `src/idempotency/payload.rs` and `src/idempotency/record.rs`. Impact: the
  legacy adapter must not change either behaviour (C2).
- Observation: Wildside does not depend on `actix_v2a` for idempotency; it
  keeps local copies of the same types and stores `payload_hash` as 32 raw
  bytes scoped by `(key, user_id, mutation_type)`. Corbusier pins `actix_v2a`
  at Git revision `7cc8d8c` and discards the parsed key. Evidence: consumer
  survey on 2026-12-25 (Wildside and Corbusier `main`). Impact: source
  compatibility matters to Corbusier; byte compatibility of the legacy hash
  matters to Wildside's stored rows.
- Observation: the users' guide example workspace declares only `actix_v2a`,
  `actix-web`, `serde`, `url`, and `utoipa`, and builds offline. Evidence:
  `tests/documentation_examples/workspace.rs`, `manifest`. Impact: `EP-M5` adds
  `serde_json` and `uuid` there, both already locked.
- Observation: `docs/users-guide.md` has no idempotency section at all.
  Evidence: headings at `f535f24`. Impact: `EP-M5` adds a new section and does
  not edit an existing one.
- Observation: workflows are constrained by in-repository tests, not only by
  the CV-005 gate: every job must install the pinned Netsuke before using it,
  and runner placement is tabulated. Evidence:
  `tests/netsuke_workflow_contract.rs` and
  `tests/runner_placement/placement_cases.rs`. Impact: the proof workflow in
  `EP-M5` is specified to conform.

## Decision log

- D1. Decision: operation identity is a concrete value type with five named
  slots, `tenant`, `principal`, `operation`, `target`, and `key`. Tenant,
  principal, and target hold an `IdentitySegment`: validated, byte-exact UTF-8
  text of 1 to 1,024 bytes with no surrounding whitespace. A UUID segment is
  its canonical lowercase hyphenated text, so there is one representation per
  value. The target is absent or one segment. Rationale: ADR 0003 asks whether
  scope should use generic domain wrappers or a validated opaque encoding. The
  three consumers fit the slots directly: Wildside uses principal, operation,
  and key; Corbusier hooks use tenant, operation, target (`hook_id`), and key
  (`trigger_context_id`, a UUID); Mornington uses principal (actor), operation,
  target, and key. Named slots let the roadmap's "principal, tenant, operation,
  and target isolation" be stated and tested by name. Rejected, as the
  strongest alternative: `OperationIdentity<S, T>` with consumer types that
  push fields into a crate-owned encoder. That keeps framing in the crate, but
  generics would spread into the contracts of 3.1.2 and the harness of 3.2.1,
  and canonical bytes would differ per consumer mapping. Also rejected after
  review: separate UUID and text segment kinds (two spellings of one identifier
  would be two identities), and multi-segment target paths and distinct
  `collection` and `resource` constructors (no consumer needs them, and they
  can be added later without changing existing bytes). Date/Author: 2026-12-25,
  planning agent; accepted on 2026-12-29.
- D2. Decision: identity has one canonical byte encoding, version 1, built from
  tagged, length-prefixed fields in a fixed order. `OperationIdentityDigest` is
  the encoding version followed by the SHA-256 digest of those bytes, 33 bytes
  in all, written as `v1:<64 lowercase hex>` in text. Rationale: the design
  forbids delimiter concatenation. A tag byte, an eight-byte big-endian length,
  and then the value is the standard remedy (the same idea as `encode_string`
  in NIST SP 800-185 TupleHash) and is injective by a short prefix argument,
  which makes the proof tractable. Mornington's design calls for "a versioned
  collision-resistant digest of actor, operation, target, and key"; carrying
  the version in the stored digest means a future version 2 cannot silently
  miss version 1 rows. Rejected: JSON or CBOR encoding of a struct, which
  brings a serializer's canonical-form rules into the trusted base.
  Date/Author: 2026-12-25, planning agent; accepted on 2026-12-29.
- D3. Decision: a request fingerprint is a pair of profile and 32-byte digest.
  A profile names the algorithm, the consumer's normalization revision, and,
  for keyed algorithms, a key identifier. Comparing fingerprints with different
  profiles yields `ProfileMismatch`, never match, conflict, or absent. The
  comparison enum is `#[must_use]` and offers no boolean helper other than
  `is_match`. A well-formed profile this build does not recognize still parses,
  round-trips unchanged, and can never be matched. Rationale: the design
  requires that "profile changes must not silently bypass old records". A third
  outcome that must be matched on is the smallest mechanism that guarantees it.
  Helpers such as `is_payload_conflict` were removed after review because
  `if !is_payload_conflict()` treats a profile mismatch as a match. Unknown
  profiles parse because a decode failure is commonly mapped to "not found" by
  callers, which would re-run the mutation after a rollback. Key rotation is a
  profile change and reuses the same path. Date/Author: 2026-12-25, planning
  agent; accepted on 2026-12-29.
- D4. Decision: version 1 profiles keep the crate's existing JSON
  canonicalization (recursive object-key sort by UTF-8 bytes, compact
  `serde_json` output) and do not adopt RFC 8785 (JSON Canonicalization
  Scheme). The names `sha256-canonical-json-v1` and
  `hmac-sha256-canonical-json-v1` permanently mean identity encoding version 1
  and this canonical form. Rationale: `AGENTS.md` requires reuse of equivalent
  behaviour. RFC 8785 would add a dependency and change number and key-order
  rules, with no current consumer needing cross-language fingerprints. A later
  profile can add it without disturbing stored records. Pinning the identity
  encoding version into the algorithm name means a future encoding change
  surfaces as `ProfileMismatch`, not as a false `PayloadConflict`. Date/Author:
  2026-12-25, planning agent.
- D5. Decision: sensitive requests use a keyed profile, HMAC-SHA-256 with a
  consumer-held key of at least 32 bytes, implemented with the `hmac` crate.
  Both version 1 algorithms bind the identity digest into the hashed input. Key
  material is not zeroized on drop in this task. Rationale: an unkeyed hash of
  a low-entropy request (a preference toggle, a short code) lets anyone who can
  read the store confirm guesses offline, and equal payloads produce equal
  hashes across users. A keyed hash removes the guessing oracle for a reader
  without the key; binding identity removes cross-record equality. Handwritten
  HMAC is rejected: cryptographic constructions are not reimplemented here.
  Zeroization would need the `zeroize` crate, which is not authorized; the
  owner may add it (see "Owner decisions"). Fallback if `hmac` is refused: ship
  only the unkeyed profile, document that sensitive intents must not be
  fingerprinted with it, and record roadmap 3.1.1's threat-model bullet as only
  partly discharged, which requires the owner's explicit acceptance.
  Date/Author: 2026-12-25, planning agent; `hmac` authorized on 2026-12-29.
- D6. Decision: legacy migration is explicit and additive. The existing
  algorithm is the named profile `legacy-sha256-canonical-json`. New code
  cannot compute a legacy fingerprint through `RequestFingerprinter`; the only
  way to obtain one from a payload is the existing `canonicalize_and_hash`
  followed by `RequestFingerprint::from_legacy_payload_hash`. A record that had
  no scope is given identity with `OperationScope::legacy_unscoped()`, which
  writes a distinct marker field, so it can never equal a tenant-scoped,
  principal-scoped, or any future unscoped identity. There is no serde default
  for a missing profile, and no `adopt_legacy` convenience function. Rationale:
  ADR 0002 states that "legacy records without scope cannot be silently
  assigned new meaning". Compatibility is owed to two real things: Wildside's
  stored 32-byte hashes and Corbusier's pinned use of the existing functions.
  `adopt_legacy` was removed after review because it was
  `OperationIdentity::new` with cloned fields and no consumer stores
  `IdempotencyRecord`. A store reading its own rows uses
  `RequestFingerprint::from_stored_parts`. Date/Author: 2026-12-25, planning
  agent; accepted on 2026-12-29.
- D7. Decision: formal proof with Verus is used for exactly one property,
  injectivity of the canonical field encoding and of the identity field layout,
  proved on an independent model. Fingerprint comparison, profile parsing, and
  the legacy adapter use tests. Rationale: injectivity must hold for sequences
  of any length and bytes of any value, which is unbounded, and every isolation
  claim rests on it; the roadmap says "prove". Comparison is a three-way
  function with a finite truth table. Collision resistance of SHA-256 and the
  security of HMAC are axioms. One reviewer argued for deferring Verus because
  a test-only decoder with a round-trip property already gives constructive
  evidence of injectivity. That evidence is adopted as the model-to-code link
  (D9), but it is sampled, so the proof is kept. The owner may choose deferral
  (see "Owner decisions"); the plan then loses `EP-M2`'s proof and the
  roadmap's "prove" is discharged by sampled evidence only. Date/Author:
  2026-12-25, planning agent.
- D8. Decision: publish `fingerprint_self_test()`, a function that recomputes
  built-in golden vectors, parsed from raw JSON text, and returns an error
  naming the first mismatch. It is not run implicitly. Rationale: the
  `serde_json` feature and version risks only show themselves in the consumer's
  build, so the check must be callable there. Running it in a constructor would
  make every constructor fallible and do hidden work. Date/Author: 2026-12-25,
  planning agent.
- D9. Decision: Kani is not used in this task. The link between the Verus
  model and the production encoder is a test-only total decoder with the
  property `decode(encode(fields)) == fields`, concrete vectors at value
  lengths 0, 1, 255, 256, and 65,536, a contract test that fails when the
  model's tags, version, or frame layout constants differ from production, and
  a proof workflow that runs on pull requests touching either file. Rationale:
  the draft proposed one Kani harness at bounds of two fields of two bytes.
  Review showed it could not detect the drift it was meant to guard against (a
  length truncated to one byte is invisible at two bytes), would require Kani
  to build the whole Actix dependency graph under its own toolchain, and would
  add a second prover for one small function. The `kani` skill says not to
  apply Kani where a property test suffices and to record a declined harness
  with its justification; the developers' guide records it. The unbounded
  property belongs to Verus; the bounded one adds little. Date/Author:
  2026-12-25, planning agent, after design review.
- D10. Decision: compile-time contracts are expressed as `compile_fail`
  doctests and a signature-pinning integration test, not `trybuild`. Rationale:
  `trybuild` starts its own compiler build and would need a warm-up step and a
  new dependency (C10, C11). Doctests compile against the already built crate.
  Date/Author: 2026-12-25, planning agent.
- D11. Decision: `OperationIdentity` does not implement `Serialize` or
  `Deserialize` in this task, and its canonical bytes are not public.
  `OperationIdentityDigest`, `FingerprintProfile`, and `RequestFingerprint`
  have text forms and serde so a store can keep them in single columns; byte
  accessors serve binary columns. Rationale: a serialized identity struct would
  be a persisted format with no consumer yet. Stores either keep their own
  columns, reading segments with `as_str`, or keep the digest. The record shape
  belongs to roadmap 3.1.2. Date/Author: 2026-12-25, planning agent.
- D12. Decision: the required and optional header extractors described in
  design section "Scoped operation identity" are excluded from this plan.
  Rationale: roadmap 3.2.2 assigns them explicitly, together with ADR 0004's
  status mappings. `extract_idempotency_key` is preserved untouched.
  Date/Author: 2026-12-25, planning agent.
- D13. Decision: the eight-byte big-endian length is produced by one private
  helper that may carry at most two item-scoped expectations, for
  `clippy::big_endian_bytes` and, only if the compiler requires it, one
  conversion lint. A compile-time assertion states that `usize` is at most 64
  bits. Rationale: a fixed byte order is the purpose of the function, which is
  the case the lint asks authors to confirm. Avoiding the lint by hand-rolled
  shifts would trip other denied lints and be harder to read. Date/Author:
  2026-12-25, planning agent, after design review.
- D14. Decision: profile upgrade is handled by a `FingerprinterSet` lookup,
  not by a library function that takes a normalizer closure. Rationale: the
  draft's `verify` took a closure returning `Option`, which collapsed
  normalizer errors into "unverifiable" and would have to run inside a store's
  atomic claim in 3.1.2. A set that maps a stored profile to the fingerprinter
  able to recompute it keeps errors typed and lets a caller precompute one
  candidate fingerprint per supported profile before claiming. The fail-closed
  rule is then a `None` branch the caller must write; the users' guide gives
  the recipe as a tested example and a behavioural scenario exercises it.
  Date/Author: 2026-12-25, planning agent, after design review.

## Outcomes & retrospective

Not yet started. At completion, compare the result with "Purpose / big
picture", record which proof obligations were discharged and which rest on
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
  UUID, normalizes its spelling, and serializes as a string, and
  `IdempotencyKeyValidationError`.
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

- A segment is a validated, bounded, byte-exact text value naming one tenant,
  principal, or target.
- A field is a pair of a one-byte tag and a byte string.
- A frame is the encoding of one field: tag, then length as eight big-endian
  bytes, then the bytes.
- Injective means two different inputs never produce the same output.
- A profile is the named set of rules that produced a fingerprint.
- Intent is the validated, normalized request content a consumer chooses to
  fingerprint, as a parsed JSON value, before server-generated identifiers or
  timestamps are added.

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
`Slot<...>` fields; `tests/sse_wire_contract_bdd.rs` is the reference. Step
text uses `{name}` placeholders, so literal braces cannot appear in a step;
scenarios below name payloads and do not quote JSON. Snapshots live in
`tests/snapshots/` for integration tests and beside the module for unit tests.
Examples in `docs/users-guide.md` are preceded by
`<!-- tested-example: <identifier> -->` and are compiled and run by
`tests/documentation_examples_tests.rs` and
`tests/documentation_examples_bdd.rs` in an offline scratch workspace whose
manifest is generated by `tests/documentation_examples/workspace.rs`.

Existing contract tests that constrain this work: `tests/netsuke_actions.rs`
tests Netsuke actions in a sandbox; `tests/netsuke_workflow_contract.rs`
requires every workflow job to install the pinned Netsuke before using it;
`tests/runner_placement.rs` tabulates each job's runner and timeout in
`tests/runner_placement/placement_cases.rs`.

Installed on this host but not configured by the repository: `prover-tools` (the
`rust-prover-tools` installer and runner), `cargo-nextest`, `whitaker`,
`mdtablefix`, `markdownlint-cli2`, and `nixie`. Verus is not installed.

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
  `rust-unit-testing`, `proptest`, `verus`, `hexagonal-architecture`,
  `arch-decision-records`, and `execplans`. The `kani` skill was consulted and
  its use declined (D9). Use `codegraph-mcp` for code navigation and
  `firecrawl-mcp` for external lookups.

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
- `GAP-NO-PROOF-TOOLING`: no Verus wiring exists.
- `GAP-NO-GUIDE`: the users' guide does not document idempotency.

Trace links:

```plaintext
REQ-SCOPE      -> D1      -> EP-M1 -> INV-ISOLATION -> scoped_identity.feature
REQ-ENCODING   -> D2, D7  -> EP-M1, EP-M2 -> L-FIELDS-INJECTIVE -> verus/operation_identity_encoding.rs
REQ-CONFLICT   -> D3      -> EP-M3 -> INV-CONFLICT -> request_fingerprint.feature
REQ-PROFILE    -> D3, D14 -> EP-M3 -> INV-PROFILE-NO-BYPASS -> fingerprint tests, request_fingerprint.feature
REQ-NORMALIZED -> D4, D8  -> EP-M3, EP-M4 -> INV-DETERMINISTIC -> properties, golden vectors, self-test
REQ-SENSITIVE  -> D5      -> EP-M4, EP-M5 -> INV-KEYED -> key tests, design threat model
REQ-LEGACY     -> D6      -> EP-M1, EP-M4 -> INV-LEGACY-BYTES -> idempotency_api_preservation_tests.rs
REQ-ADAPTERS   -> D6, D10 -> EP-M1, EP-M4 -> INV-API-PRESERVED -> idempotency_api_preservation_tests.rs
REQ-DOMAIN     -> C3      -> EP-M1 -> INV-NO-ACTIX -> idempotency_domain_boundary_tests.rs
REQ-ADR        -> D1-D6   -> EP-M5 -> ADR 0003 "Decisions recorded for task 3.1.1"
GAP-NO-PROOF-TOOLING -> EP-M2, EP-M5 -> netsuke build verus, proofs.yml
GAP-NO-GUIDE   -> EP-M5 -> users' guide tested examples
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

A model identity is a record of an optional tenant, an optional principal, a
legacy flag, an operation, an optional target, and a 16-byte key, each a byte
sequence. `fields(identity)` is the following list, in this order. An absent
optional slot contributes no field.

```plaintext
TENANT    (0x01)  zero or one field    value = segment text bytes
PRINCIPAL (0x02)  zero or one field    value = segment text bytes
LEGACY    (0x03)  zero or one field    value = empty; present for legacy scope
OPERATION (0x04)  exactly one field    value = UTF-8 of the operation name
TARGET    (0x05)  zero or one field    value = segment text bytes
KEY       (0x06)  exactly one field    value = the 16 bytes of the UUID
```

`VERSION` is `0x01`. Identity versions stay below `0x10`.

The fingerprint input reuses `encode` with its own field list, so one encoder
and one proof serve both. Its tags start at `0x10`, so a fingerprint input and
identity bytes can never be equal: they differ in the first byte.

```plaintext
DOMAIN   (0x10)  value = ASCII "actix-v2a/request-fingerprint"
PROFILE  (0x11)  value = UTF-8 of the profile's canonical text form
IDENTITY (0x12)  value = the 33-byte versioned identity digest
INTENT   (0x13)  value = canonical compact JSON bytes of the intent
```

Preconditions are enforced by construction: segments and operation names are
validated when built, and Rust slice lengths fit in 64 bits on every supported
platform. Malformed inputs are rejected with typed errors before any encoding
happens, so `encode` is total on values that exist.

Fingerprint comparison is a total function of two `(profile, digest)` pairs:

```plaintext
compare(s, i) = ProfileMismatch  if s.profile != i.profile, or either is unrecognized
              = Match            if profiles are equal and recognized, and digests are equal
              = PayloadConflict  otherwise
```

Production identity equality is structural equality of the slots. It agrees
with the model because each slot has exactly one representation: segments are
byte-exact text, `MutationType` is byte-exact text, and `IdempotencyKey` always
holds the normalized spelling of its UUID.

### Invariants and lemmas

- `L-BE64-INJECTIVE`: for `m, n < 2^64`, `be64(m) == be64(n)` implies
  `m == n`, and `len(be64(n)) == 8`.
- `L-FRAME-PREFIX`: if `frame(a) ++ x == frame(b) ++ y` then `a == b` and
  `x == y`. This is the step that makes concatenation safe.
- `L-FIELDS-INJECTIVE`: for all field lists `xs` and `ys`,
  `encode(xs) == encode(ys)` implies `xs == ys`. Establishes `REQ-ENCODING`.
- `L-IDENTITY-FIELDS`: `fields(a) == fields(b)` implies `a == b`, including
  the cases where an optional slot is absent in one and present in the other.
  This is where distinct tags matter.
- `T-IDENTITY-INJECTIVE`: `identity_bytes(a) == identity_bytes(b)` implies
  `a == b`. Composes the two lemmas above.
- `INV-ISOLATION`: two production identities that differ in any one of
  tenant, principal, legacy marker, operation, target, or key are unequal, have
  different canonical bytes, and, under `AXIOM-SHA256`, different digests.
  Establishes `REQ-SCOPE`.
- `INV-CODE-MATCHES-MODEL`: the production encoder emits exactly the frames
  the model defines, for any field list.
- `INV-VERSIONED`: the stored digest carries its encoding version, and parsing
  a digest with an unknown version fails with a version error, not a format
  error.
- `INV-DETERMINISTIC`: fingerprinting the same identity, profile, key, and
  equal JSON value yields the same fingerprint, whatever order the object keys
  were written in. Establishes `REQ-NORMALIZED`.
- `INV-CONFLICT`: under one profile and identity, intents with different
  canonical bytes yield `PayloadConflict`, never `Match`, subject to
  `AXIOM-SHA256`. Establishes `REQ-CONFLICT`.
- `INV-PROFILE-NO-BYPASS`: `compare` returns `Match` only when both profiles
  are equal and recognized; an unrecognized profile parses, round-trips, and
  never matches; `FingerprinterSet::for_profile` returns `None` for any profile
  it cannot recompute, including the legacy profile. Establishes `REQ-PROFILE`.
- `INV-KEYED`: a keyed fingerprint depends on the key; the key type cannot be
  serialized, displayed, cloned, or compared, and `Debug` prints no key byte;
  keys shorter than 32 bytes are rejected. Part of `REQ-SENSITIVE`.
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
  function for a uniformly random secret key of at least 32 bytes (RFC 2104).
  Boundary: keyed profiles. The crate checks length, not entropy.
- `AXIOM-SERDE-JSON`: for a fixed `serde_json` version and feature set,
  parsing JSON text to a `Value` and `serde_json::to_vec` of a `Value` are
  deterministic. Boundary: `INTENT` bytes. The "fixed version and feature set"
  condition is not guaranteed in a consumer's build; that is the risk
  `fingerprint_self_test` exposes against the real interface.
- `AXIOM-UUID`: `Uuid::as_bytes` is a bijection between UUID values and 16
  bytes, and `Uuid`'s `Display` is one canonical lowercase spelling. Boundary:
  `KEY` field and `IdentitySegment::from_uuid`.
- `AXIOM-USIZE`: `usize` values fit in 64 bits on supported targets.
  Boundary: the length prefix. A compile-time assertion checks this.
- `AXIOM-VERUS`: the pinned Verus release with Z3 is sound for the constructs
  used.

### Methods per obligation

- Obligation: `L-BE64-INJECTIVE`, `L-FRAME-PREFIX`, `L-FIELDS-INJECTIVE`,
  `L-IDENTITY-FIELDS`, `T-IDENTITY-INJECTIVE`. Method: Verus proof on the
  abstract model. Rationale: the claim quantifies over sequences of any length
  and all byte values; sampling cannot establish it, and every isolation claim
  depends on it. Domain: all field lists over `Seq<u8>` values shorter than
  2^64; all model identities. Artefact: `verus/operation_identity_encoding.rs`.
  Evidence: `netsuke build verus` reports every proof function verified with
  zero errors, run with `--no-cheating` if the pinned release supports it.
  Before the inductive lemma is written, the top-level theorem must fail to
  verify (red). Non-vacuity: a proof function exhibits two concrete unequal
  field lists and shows their encodings differ, and one exhibits a model
  identity for each scope shape. Negative control 1: temporarily change the
  model's `frame` to omit the length; `L-FIELDS-INJECTIVE` must stop verifying,
  and the witness `[(1, [1])]` against `[(1, []), (1, [])]` (both become
  `[1, 1]`) must be provable as a collision. Negative control 2: temporarily
  give TENANT and PRINCIPAL the same tag; `L-IDENTITY-FIELDS` must stop
  verifying, with a tenant-only identity colliding with a principal-only one.
  Revert both. Inspect the file for `assume`, `admit`, and `external_body`:
  none permitted. Residual gap: the proof is about the model, not the Rust
  encoder; see the next obligation.
- Obligation: `INV-CODE-MATCHES-MODEL`.
  Method: property test with a test-only total decoder; boundary vectors; a
  drift-detecting contract test. Rationale: a left inverse is constructive
  evidence of injectivity on the executable code, and the decoder is written
  from the model's frame definition, not from the encoder, so the two are
  independent. This is sampled evidence and is described as such. Domain: field
  lists of 0 to 8 fields, arbitrary tags, values of 0 to 300 bytes, plus fixed
  vectors with value lengths 0, 1, 255, 256, and 65,536 so every length byte
  position that can vary in practice is exercised. Artefact:
  `src/idempotency/identity/encoding.rs` unit tests (`decode_inverts_encode`,
  `length_prefix_boundaries`); `tests/encoding_model_contract_tests.rs`, which
  reads the model file and the production constants through `cap_std::fs_utf8`
  and fails if a tag, the version, or the length width differs. Evidence:
  properties and vectors pass. Non-vacuity: the decoder rejects truncated input
  in a named case; a seeded fault that writes the length as one byte must fail
  the 256-byte vector, and one that omits the tag must fail the round trip. The
  contract test asserts that it found every expected constant, so it cannot
  pass on an empty file. Residual gap: the contract test detects drift in
  constants, not in logic; logic drift is caught by the property and by the
  pull-request proof workflow only if the model is edited to match.
- Obligation: `INV-ISOLATION`, `INV-VERSIONED` on production types.
  Method: `rstest` table for each single-slot difference; `proptest` over
  generated identities; golden-vector snapshots; behavioural scenarios.
  Rationale: the table shows the production constructors realize each case the
  proof covers; the property covers a broad space with an oracle (structural
  equality of generated inputs) independent of the encoder. Domain: every scope
  shape (tenant, principal, both, legacy), segments of 1 and 1,024 bytes and
  multi-byte UTF-8, operation names, target present or absent, random keys.
  Pairs are generated independently and by mutating one slot. Artefact:
  `src/idempotency/identity/` unit tests with `insta` snapshots;
  `tests/features/scoped_identity.feature`. Evidence: all pass; snapshots
  record hex canonical bytes and digests for a fixed vector set. Non-vacuity:
  the table has at least one case per slot, one for the legacy marker, and the
  delimiter-forgery case; classification counts confirm both "equal" and
  "differ in exactly one slot" classes occur; a mutation that drops the tenant
  field from the field list must fail the tenant case. Regression files are
  committed.
- Obligation: `INV-DETERMINISTIC`, `INV-CONFLICT`, `INV-IDENTITY-BOUND`.
  Method: `proptest` with a generated JSON value strategy; `rstest` named cases
  parsed from raw text for numbers, Unicode, and key order; golden vectors.
  Rationale: a relation over a broad input space, with `serde_json::Value`
  equality as an oracle independent of the fingerprint code. Domain: nested
  objects and arrays to depth 4, strings, integers, floats, booleans, null;
  raw-text cases `1.0`, `1e2`, `-0.0`, an integer above `u64::MAX`, and objects
  with keys written out of order. Artefact: `src/idempotency/fingerprint/` unit
  tests. Evidence: properties pass with committed regression files.
  Non-vacuity: classification shows equal-value and different-value pairs both
  occur. A seeded fault that changes canonical bytes (for example
  pretty-printing) must fail a golden vector. One control is not realizable
  here and is recorded as such: because this crate's test build stores JSON
  objects sorted, a fault that skips the key sort cannot fail any test in this
  repository. The sort is exercised only in a consumer build with
  `preserve_order`, where `fingerprint_self_test` parses out-of-order keys from
  text and would fail.
- Obligation: `INV-PROFILE-NO-BYPASS`.
  Method: `rstest` table over the full comparison truth table; a `proptest`
  property that `compare` returns `Match` exactly when profiles are equal and
  recognized and digests are equal; profile text round-trip properties;
  behavioural scenarios for upgrade, retirement, rollback, and key rotation.
  Rationale: the function is finite in shape; the table is the specification.
  Domain: profiles equal or different in algorithm, revision, or key
  identifier; recognized or not; digest equal or different. Artefact:
  `src/idempotency/fingerprint/` unit tests;
  `tests/features/request_fingerprint.feature`. Evidence: all cases pass.
  Non-vacuity: a mutation that compares digests before profiles must fail the
  "same digest, different profile" case, built explicitly with
  `RequestFingerprint::from_stored_parts`; a mutation that treats two equal
  unrecognized profiles as comparable must fail its named case.
- Obligation: `INV-KEYED`.
  Method: `rstest` cases; `compile_fail` doctests. Artefact:
  `src/idempotency/fingerprint/key.rs`. Evidence: two keys give different
  fingerprints for one input; a 31-byte key is rejected; `format!("{key:?}")`
  contains no key byte; serializing, cloning, or displaying a key does not
  compile. Non-vacuity: each doctest names the expected error code so it cannot
  pass for an unrelated reason; verify once by temporarily deriving `Serialize`
  and watching the doctest fail.
- Obligation: `INV-LEGACY-BYTES`, `INV-API-PRESERVED`.
  Method: golden vectors and a signature-pinning integration test, written and
  passing as the first commit of `EP-M1`, before any other file changes.
  Artefact: `tests/idempotency_api_preservation_tests.rs` and snapshots. The
  test coerces each existing function to an explicit function-pointer type,
  snapshots each serialized form, and pins `canonicalize_and_hash` output for
  fixed payloads. Evidence: passes on a tree whose `src/` equals `f535f24`, and
  still passes at the end. Non-vacuity: changing a serde attribute on
  `IdempotencyRecord` locally must fail the snapshot; revert.
- Obligation: `INV-NO-ACTIX`.
  Method: an integration test that reads the new source files through
  `cap_std::fs_utf8` and fails on forbidden imports. This is a cheap guard
  against drift, not proof of behaviour. Artefact:
  `tests/idempotency_domain_boundary_tests.rs`. Evidence: passes; fails if
  `use actix_web` is added to a new module. Non-vacuity: the test asserts it
  inspected the expected number of files.

### Formal verification decision

Verus is warranted for the encoding lemmas and nothing else (D7). It adds a
guarantee for all inputs that no amount of testing gives, on the one property
that every isolation claim reduces to. It leaves unverified the match between
model and code, which the decode round-trip property, boundary vectors, drift
contract test, and pull-request proof workflow address as sampled and
structural evidence (D9), and the cryptographic primitives, which are axioms.
Verifying the production crate directly with Verus would require `vstd` and
Verus macros in production code built by this repository's nightly toolchain
and lint suite; that cost is not justified for one function. Kani was
considered and declined (D9). Fingerprint comparison, profile text parsing,
error formatting, and the legacy adapter are straightforward and are covered by
tables, properties, and scenarios.

### Suggested BDD features

Proposed `tests/features/scoped_identity.feature`, bound from
`tests/scoped_identity_bdd.rs` (`REQ-SCOPE`, `REQ-LEGACY`, `EP-M1`):

```gherkin
Feature: Scoped operation identity
  Scenario Outline: A different <component> is a different operation
    Given the identity tenant "acme", principal "user-17", operation "notes", target "note-42" with a fixed key
    When the <component> is changed to "<other>"
    Then the two identities are not equal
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
    Given an identity with principal "a" and target "b:c"
    And an identity with principal "a:b" and target "c"
    Then their digests differ

  Scenario: An absent tenant differs from every named tenant
    Given an identity with principal "user-17" and no tenant
    And the same identity with tenant "acme"
    Then the two identities are not equal

  Scenario: A UUID has one spelling
    Given a principal segment built from a UUID
    And a principal segment built from that UUID's lowercase text
    Then the two segments are equal

  Scenario: A legacy unscoped identity equals no scoped identity
    Given an identity with the legacy unscoped scope
    And the same operation, target and key for principal "user-17"
    Then the two identities are not equal
    And their digests differ

  Scenario: An over-long segment is rejected
    When a text segment of 1025 bytes is built
    Then building fails with a segment length error

  Scenario: A digest of an unknown encoding version is refused
    When the digest text "v9:" followed by 64 hex zeros is parsed
    Then parsing fails with an unsupported version error
```

Proposed `tests/features/request_fingerprint.feature`, bound from
`tests/request_fingerprint_bdd.rs` (`REQ-CONFLICT`, `REQ-PROFILE`,
`REQ-NORMALIZED`, `REQ-SENSITIVE`, `EP-M3` and `EP-M4`). Payload names refer to
fixtures defined in the step file.

```gherkin
Feature: Versioned request fingerprints
  Scenario: The same intent is the same request
    Given an unkeyed fingerprinter at revision 1
    When the payload "greeting" is fingerprinted twice for one identity
    Then the comparison is a match

  Scenario: A changed payload under the same identity conflicts
    Given a stored fingerprint for the payload "greeting"
    When the payload "greeting-changed" is fingerprinted for the same identity
    Then the comparison is a payload conflict

  Scenario: A profile upgrade does not bypass a stored record
    Given a stored fingerprint made at revision 1
    When the same payload is fingerprinted at revision 2
    Then the comparison is a profile mismatch
    And a fingerprinter set that still holds revision 1 recomputes a match

  Scenario: A retired profile fails closed
    Given a stored fingerprint made at revision 1
    When a fingerprinter set holding only revision 2 is asked for the stored profile
    Then no fingerprinter is returned

  Scenario: A profile written by a newer build is kept but never matched
    Given a stored fingerprint whose profile text is "sha3-canonical-json-v2;r=1"
    When it is parsed and compared with itself
    Then the comparison is a profile mismatch
    And its profile text is unchanged when written back

  Scenario: A rotated key is a profile change
    Given a stored keyed fingerprint made with key identifier 1
    When the same payload is fingerprinted with key identifier 2
    Then the comparison is a profile mismatch

  Scenario: The same payload under another identity has another fingerprint
    Given the payload "greeting" fingerprinted for two different principals
    Then the two digests differ

  Scenario: A legacy payload hash keeps its bytes
    Given a payload hash produced by canonicalize_and_hash
    When it is adapted to a request fingerprint
    Then the fingerprint has the legacy profile and the same 32 bytes

  Scenario: A fingerprinter set cannot recompute the legacy profile
    When a fingerprinter set is asked for the legacy profile
    Then no fingerprinter is returned
```

The runner is `rstest-bdd`, already configured. The command is
`cargo nextest run --test scoped_identity_bdd --test request_fingerprint_bdd`.

## Plan of work

### `EP-M0` feasibility probes (prototype, not committed)

The probes answer three questions before any production code is written.
Nothing from this milestone is committed except transcripts added to "Artefacts
and notes". Work in untracked scratch files inside the worktree and delete them
afterwards; do not build in `/tmp`.

1. Does the pinned Verus release install and prove the two risky lemmas?
   Create `tools/verus/VERSION` with `0.2026.12.20.7c69201` and
   `tools/verus/SHA256SUMS` from the downloaded archive (owner action; see
   "Owner decisions"), run `prover-tools verus install --repo-root .`, and
   write a scratch proof of `L-BE64-INJECTIVE` and of `L-FRAME-PREFIX`. Check
   first whether `vstd` already provides a fixed-width integer-to-bytes
   round-trip lemma that can stand in for a handwritten `be64` argument. Record
   wall time and resource use. Go if both verify within the proof tolerance;
   otherwise escalate.
2. Does `hmac 0.13.0` build against `sha2 0.11`? Check with
   `cargo tree -i digest` after a scratch edit. Go if one `digest 0.11`
   satisfies both.
3. Which `serde_json` features are active? Record
   `cargo tree -e features -i serde_json`. At `f535f24` only default features
   are enabled.

### `EP-M1` preservation baseline, scoped identity, and canonical encoding

Assigned: `REQ-SCOPE`, `REQ-ENCODING` (executable part), `REQ-DOMAIN`, baseline
for `REQ-LEGACY` and `REQ-ADAPTERS`, `GAP-NO-SCOPE`, D1, D2, D11, D13.

First commit: add `googletest = "0.15.0"` and `pretty_assertions = "1.4.1"` to
`[dev-dependencies]`, then add `tests/idempotency_api_preservation_tests.rs`
with its snapshots, and confirm it passes while `src/` is still identical to
`f535f24`.

Then create `src/idempotency/identity/` with four files, each under 400 lines
and each opening with a `//!` comment:

- `segment.rs`: `IdentitySegment` and `IdentitySegmentError`.
- `encoding.rs`: the private field encoder. It writes frames into a small
  private sink trait implemented for `Vec<u8>` and for the hashers, so a digest
  is computed without first building the whole byte string. It takes fields and
  knows nothing about identities. This is the kernel the proof models. The
  test-only decoder lives in its `#[cfg(test)]` module.
- `digest.rs`: `OperationIdentityDigest` and its error.
- `mod.rs`: `OperationScope`, `OperationTarget`, `OperationIdentity`, and the
  mapping from an identity to its field list.

Declare the module in `src/idempotency/mod.rs` and extend the re-exports there
and in `src/lib.rs`.

Red: write the unit tests first, in each file's `#[cfg(test)] mod tests`, using
`rstest` cases, `googletest` matchers, and `pretty_assertions`. Start with the
delimiter-forgery case and the single-slot difference table. They fail to
compile for missing symbols; then, with stub bodies, fail on assertions. Green:
implement. Refactor: extract helpers to satisfy C9.

Then add the properties, the boundary vectors, the snapshot vectors (marked
provisional in their description until `EP-M2` passes),
`tests/features/scoped_identity.feature` with `tests/scoped_identity_bdd.rs`,
`tests/idempotency_domain_boundary_tests.rs`, and `compile_fail` doctests
showing that `OperationIdentity` cannot be built by struct literal.

### `EP-M2` encoding proof and model-to-code evidence

Assigned: `REQ-ENCODING` (proof), `GAP-NO-PROOF-TOOLING`, D7, D9.

Tooling on-ramp, following the `verus` skill's project on-ramp reference:

- `tools/verus/VERSION`, `tools/verus/SHA256SUMS`, and
  `tools/verus/README.md` recording how the checksum was obtained.
- `tools/rust-prover-tools/REF` holding a full commit hash of
  `leynos/rust-prover-tools`. At planning time `main` is `8529fbf`.
- `Netsukefile`: add action `verus-install`, which runs
  `prover-tools verus install --repo-root .`, and action `verus`, which runs
  `prover-tools verus run --repo-root .` with
  `--proof-file verus/operation_identity_encoding.rs`. Both invoke the tool
  through `uv tool run --from` with the Git URL of `leynos/rust-prover-tools`
  at the pinned reference, the same pattern the existing `spelling` action uses
  for its tool, so the runner is pinned. Neither is a dependency of `all`,
  `lint`, or `test`.
- `tests/netsuke_actions.rs` and its `gates` module: add cases for the new
  actions in the existing sandbox style, with a stand-in for the installer so
  no test touches the network.
- `.gitignore`: ignore `.verus/` unconditionally.

Proof. Create `verus/operation_identity_encoding.rs` with the spec functions
`be64`, `frame`, `encode`, and `fields`, then the lemmas in the order of the
verification plan. Write the top-level theorem first and observe it fail; add
supporting lemmas until it verifies. The lemma list in this plan is a
hypothesis about structure, not a commitment: record any change in "Decision
log". Run both negative controls and revert them. The directory is outside the
Cargo package, so `cargo fmt`, Clippy, and Whitaker do not see it; the spelling
gate does. The file still starts with `//!` and documents every proof function.

Add `tests/encoding_model_contract_tests.rs`.

Format freeze: when the proof and the model-to-code tests pass, remove
"provisional" from the identity snapshot descriptions. From this commit the
version 1 identity byte format is fixed.

### `EP-M3` fingerprint profiles, comparison, and unkeyed fingerprints

Assigned: `REQ-CONFLICT`, `REQ-PROFILE`, `REQ-NORMALIZED`, `GAP-NO-PROFILE`,
D3, D4, D14.

Make the canonicalizer in `src/idempotency/payload.rs` reachable inside the
crate as a `pub(crate)` function `canonical_json_bytes` that takes a `&Value`
and returns `Result<Vec<u8>, PayloadHashError>`, and have
`canonicalize_and_hash` call it, so there is one canonicalizer. The
preservation test proves its output did not change.

Create `src/idempotency/fingerprint/`:

- `profile.rs`: `IntentRevision`, `FingerprintKeyId`, `FingerprintProfile`,
  `FingerprintProfileError`, with `Display`, `FromStr`, and string serde.
- `mod.rs`: `RequestFingerprint`, `FingerprintComparison`,
  `RequestFingerprinter` (unkeyed constructor only in this milestone),
  `FingerprinterSet`, and `FingerprintError`.

Red, green, refactor: comparison truth table first, then profile text
round-trip and unknown-profile cases, then determinism and conflict properties,
then golden vectors for the fingerprint input field list. Add the unkeyed
scenarios of `tests/features/request_fingerprint.feature` with
`tests/request_fingerprint_bdd.rs`.

Format freeze: at the end of this milestone the fingerprint input layout and
the profile text grammar are fixed.

### `EP-M4` keyed fingerprints, legacy adapter, self-test, and Actix boundary

Assigned: `REQ-SENSITIVE`, `REQ-LEGACY`, `REQ-ADAPTERS`, D5, D6, D8.

- Add `hmac = "0.13.0"` to `[dependencies]` if authorized.
- `src/idempotency/fingerprint/key.rs`: `FingerprintKey` and
  `FingerprintKeyError`; add `RequestFingerprinter::hmac_sha256_v1`.
- `src/idempotency/fingerprint/legacy.rs`:
  `RequestFingerprint::from_legacy_payload_hash`.
- `src/idempotency/fingerprint/self_test.rs`: `fingerprint_self_test` and its
  vectors, stored as raw JSON text with expected digests.
- Add the keyed, legacy, and key-rotation scenarios to the feature file.
- Add `compile_fail` doctests for `FingerprintKey`, and a compile-time
  `Send + Sync` assertion for every new public type in a unit test.
- Add `tests/scoped_identity_actix_tests.rs`: an `actix_web::test` service
  whose handler calls the existing `extract_idempotency_key`, builds an
  `OperationIdentity` from a principal taken from a test-only request
  extension, fingerprints the JSON body, and claims through a mutex-guarded map
  from `OperationIdentityDigest` to `RequestFingerprint`, using the map's entry
  interface so lookup and insert are one step. Assert that two principals with
  one key both succeed, that a repeat with the same body is recognized, and
  that a repeat with a changed body is reported as a conflict. The map is test
  scaffolding, not a published store, and the status codes are chosen by the
  test and are not a contract.

### `EP-M5` documentation, ADR record, proof workflow, and roadmap closure

- `docs/adrs/adr-0003-mutation-recovery-and-replay.md`: add a section
  "Decisions recorded for task 3.1.1" stating D1 to D6 and D14 with the
  alternatives considered, and mark the first outstanding decision and the
  fingerprint-profile half of the fourth as resolved. The ADR's overall status
  stays "Proposed" because 3.1.2 and 3.1.3 questions remain open.
- `docs/shared-mutation-contract-design.md`: in "Scoped operation identity",
  replace "Concrete wrappers and generic parameters remain open under ADR 0003"
  with the chosen representation; add the byte layout, the profile model, and a
  subsection "Fingerprint storage and threat model" (content below); record
  that the encoding shape was chosen so that injectivity is a prefix argument,
  and what the proof does and does not cover. Update "Status and scope" to say
  which part is now implemented.
- `docs/users-guide.md`: new section "Scoped operation identity and request
  fingerprints" with tested examples for building an identity, fingerprinting,
  matching on the three comparison outcomes, upgrading a profile with a
  `FingerprinterSet` including the refuse branch, using a keyed profile,
  treating legacy records, and calling `fingerprint_self_test`. State plainly
  that the canonical JSON is not RFC 8785, that identifiers are byte-exact,
  that segments must not be secrets, and that numbers too large for
  `serde_json` should be sent as strings. Add `serde_json` and `uuid` to the
  manifest in `tests/documentation_examples/workspace.rs`.
- `docs/developers-guide.md`: module internals; the reuse policy; the proof
  inventory (file, lemmas, what is proved and what is not); the declined Kani
  harness with its justification; the new Netsuke actions; the two new testing
  dependencies. Replace the "not implemented yet" sentence for this part of
  "Planned mutation and HTTP extensions".
- `AGENTS.md`: add the new actions to the list of Netsuke actions.
- `docs/repository-layout.md`: `verus/` and `tools/`.
- `docs/contents.md`: add this ExecPlan.
- `.github/workflows/proofs.yml`: one job that installs the pinned Netsuke
  and `ninja-build` exactly as `ci.yml` does, runs
  `netsuke build verus-install` and `netsuke build verus`, has an explicit
  timeout, and uses a hosted `ubuntu-24.04` runner. Triggers:
  `workflow_dispatch`, a weekly schedule, and `pull_request` filtered to
  `verus/**`, `tools/verus/**`, `tools/rust-prover-tools/**`, and
  `src/idempotency/identity/encoding.rs`. Add its row to `PLACEMENTS` in
  `tests/runner_placement/placement_cases.rs`. Run
  `netsuke build test-workflow-contracts` and `netsuke build test`.
- `docs/roadmap.md`: tick 3.1.1 last, after every gate and proof passes.

Threat model content for the design document. Assets: request content, tenant
and principal identifiers, and key material. Adversaries: a reader of the store
or its backups; a reader of logs; another tenant's user. What each stored value
reveals: an unkeyed fingerprint lets a store reader confirm a guess of a
low-entropy request and, in the legacy profile, shows when two users sent the
same payload; a version 1 fingerprint is bound to its identity, so equal
payloads under different identities differ; a keyed fingerprint resists
guessing by a reader without the key. The identity digest is unkeyed in every
profile, so a store reader who knows the client key can confirm guesses of
tenant, principal, and target; segments must therefore not be secrets. Profile
text reveals the algorithm, revision, and key identifier. Key handling: keys
are injected, at least 32 bytes, should be uniformly random, are never
serialized or printed, and are not zeroized. Digest comparison is not
constant-time, which is acceptable because only requests already resolved to
the same identity are compared and the caller submits a payload, not a digest.
Length extension does not apply because the unkeyed variant holds no secret.
Reusing a key identifier for a different key fails closed as a payload
conflict. Non-goals: confidentiality against a holder of the key, and
protection of response snapshots, which belongs to 3.1.3.

Search for stale claims with the codegraph documentation search for "not
implemented yet", "remain open under ADR 0003", and "no principal or target
scope", excluding `docs/execplans/`.

## Milestones and plateaus

- `EP-M0`. Outcome: three go or no-go answers recorded; tree unchanged.
  Acceptance: transcripts in "Artefacts and notes". Recovery: delete scratch
  files and, if wanted, the `.verus/` directory and the rustup toolchain Verus
  installed. Remaining gaps: everything. Compatibility decision: none.
- `EP-M1`. Outcome: the existing surface is pinned by tests, and identities
  can be built, compared, and digested. Requirements: `REQ-SCOPE`, executable
  `REQ-ENCODING`, `REQ-DOMAIN`. Acceptance: preservation test passed before any
  `src/` change; unit, property, vector, behavioural, boundary, and doctests
  pass; all three gates pass. Conformance check: slots match D1; no Actix
  import; no serde on identity; only the two test crates added; lint
  expectations within D13; format marked provisional; trace links current.
  Recovery: revert the milestone commits; nothing persists. Remaining gaps:
  proof, fingerprints. Compatibility decision: none.
- `EP-M2`. Outcome: encoding injectivity proved on the model, the code tied
  to the model by tests, and the identity format frozen. Requirements:
  `REQ-ENCODING`, `GAP-NO-PROOF-TOOLING`. Acceptance: `netsuke build verus`
  succeeds; both negative controls recorded; model contract test passes; gates
  pass. Conformance check: no trusted shortcuts; model matches the layout in
  this plan; new actions are outside `all`; trace links current. Recovery: if
  the proof forces a format change, change `encoding.rs`, the model, and the
  provisional snapshots in the same commit. Remaining gaps: fingerprints.
  Compatibility decision: none.
- `EP-M3`. Outcome: fingerprints with profiles, three-way comparison, profile
  sets, and the unkeyed algorithm; fingerprint layout frozen. Requirements:
  `REQ-CONFLICT`, `REQ-PROFILE`, `REQ-NORMALIZED`. Acceptance: unit, property,
  and behavioural tests pass; preservation test still passes; gates pass.
  Conformance check: `canonicalize_and_hash` output unchanged; no dependency
  added; no persisted record struct; trace links current. Recovery: revert.
  Remaining gaps: keyed profile, legacy adapter, self-test. Compatibility
  decision: none.
- `EP-M4`. Outcome: keyed profile, legacy adapter, self-test, and behaviour
  shown through Actix. Requirements: `REQ-SENSITIVE`, `REQ-LEGACY`,
  `REQ-ADAPTERS`. Acceptance: all tests and doctests pass; gates pass.
  Conformance check: only `hmac` added and only if authorized; legacy bytes
  unchanged; trace links current. Recovery: revert; the legacy surface is
  untouched by construction. Remaining gaps: documentation. Compatibility
  decision: Wildside's stored 32-byte hashes and Corbusier's pinned use of
  existing functions require the legacy profile and unchanged signatures.
- `EP-M5`. Outcome: decisions recorded, guides current, proofs run in CI,
  roadmap ticked. Requirements: `REQ-ADR`, `GAP-NO-GUIDE`. Acceptance: all
  gates including `markdownlint`, `nixie`, `spelling`, and
  `test-workflow-contracts` pass; documentation examples pass. Conformance
  check: ADR 0003 records each decision with alternatives; design and guides
  agree with code; no completed ExecPlan edited. Recovery: revert documentation
  and workflow commits. Remaining gaps: none within 3.1.1. Compatibility
  decision: none.

## Concrete steps

All commands run from the repository root. Use `set -o pipefail` so a failed
gate cannot pass through `tee`. Log names follow
`/tmp/$ACTION-$(get-project)-$(git branch --show-current).out`.

Focused commands:

```plaintext
EP-M1 base:  cargo nextest run --test idempotency_api_preservation_tests
             -> passes with src/ unchanged from f535f24
EP-M1 red:   cargo nextest run idempotency::identity
             -> compile error for missing `IdentitySegment`, then, with stubs,
                assertion failures in the single-slot table
EP-M1 green: cargo nextest run idempotency::identity
             cargo nextest run --test scoped_identity_bdd \
               --test idempotency_domain_boundary_tests
             -> all pass
EP-M2 red:   netsuke build verus
             -> top-level theorem reported as not verified
EP-M2 green: netsuke build verus  -> "verification results:: N verified, 0 errors"
             cargo nextest run --test encoding_model_contract_tests -> passes
EP-M3 red:   cargo nextest run idempotency::fingerprint -> failures as above
EP-M3 green: cargo nextest run idempotency::fingerprint
             cargo nextest run --test request_fingerprint_bdd -> all pass
EP-M4:       cargo nextest run --test request_fingerprint_bdd \
               --test scoped_identity_actix_tests
             cargo test --doc --workspace --all-features -> all pass
```

Repository gates, in order, at the end of every milestone that changes code:

```bash
set -o pipefail
P=$(get-project); B=$(git branch --show-current)
netsuke build check-fmt 2>&1 | tee "/tmp/check-fmt-$P-$B.out"
netsuke build lint      2>&1 | tee "/tmp/lint-$P-$B.out"
netsuke build test      2>&1 | tee "/tmp/test-$P-$B.out"
```

Additional gates in `EP-M5` and whenever Markdown changes. The formatter may
need a second pass before `check-fmt` agrees with it.

```bash
netsuke build fmt
netsuke build spelling     2>&1 | tee "/tmp/spelling-$P-$B.out"
netsuke build markdownlint 2>&1 | tee "/tmp/markdownlint-$P-$B.out"
netsuke build nixie        2>&1 | tee "/tmp/nixie-$P-$B.out"
netsuke build test-workflow-contracts 2>&1 | tee "/tmp/workflow-contracts-$P-$B.out"
```

Proof checks, separate from the ordinary gates and needing network access for
the first install:

```bash
netsuke build verus-install 2>&1 | tee "/tmp/verus-install-$P-$B.out"
netsuke build verus         2>&1 | tee "/tmp/verus-$P-$B.out"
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
  delimiter-forgery case in `idempotency::identity`; the decode round-trip and
  boundary vectors; the comparison truth table in `idempotency::fingerprint`;
  both behavioural suites; the Actix boundary test.
- `tests/idempotency_api_preservation_tests.rs` passed before any `src/`
  change and still passes, showing `canonicalize_and_hash` and every legacy
  serialized form are unchanged.
- `netsuke build verus` verifies `L-BE64-INJECTIVE`, `L-FRAME-PREFIX`,
  `L-FIELDS-INJECTIVE`, `L-IDENTITY-FIELDS`, and `T-IDENTITY-INJECTIVE` with
  zero errors and no trusted shortcuts, and both recorded negative controls
  failed as predicted.
- `netsuke build check-fmt`, `netsuke build lint`, `netsuke build markdownlint`,
  `netsuke build nixie`, `netsuke build spelling`, and
  `netsuke build test-workflow-contracts` pass.
- ADR 0003, the design document, the users' guide, and the developers' guide
  describe what the code does, and roadmap 3.1.1 is ticked.

Quality criteria:

- Tests: all of the above; no ignored tests; property regression files
  committed.
- Verification: every obligation in "Methods per obligation" discharged, with
  the key-sort control that cannot be run here recorded as such.
- Lint: zero warnings from Clippy, rustdoc, and Whitaker; no suppression
  beyond D13.
- Performance: no threshold. Encoding and hashing are linear in input size
  and digests are computed by streaming frames into the hasher; no benchmark is
  added.
- Security: the threat model in the design document is reviewed by the owner;
  no key material or segment text appears in any snapshot, log, error, or
  `Debug` output.

Checks only the owner or a human can make are listed under "Owner decisions".

## Idempotence and recovery

Every step is additive and can be repeated. Tests and gates are safe to rerun.
`prover-tools` installs are idempotent. Snapshot changes are reviewed with
`cargo insta review`, never accepted blindly. If a milestone fails its gates
after three attempts, stop, record the state in "Progress", and escalate.
Rolling back is `git revert` of the milestone's commits; before any consumer
adopts a revision containing this work, no stored data depends on the new
formats. After `EP-M2`'s format freeze, a change to the version 1 identity
layout is not a fix: it needs a new encoding version, new algorithm names (D4),
and an entry in "Decision log". The same holds for the fingerprint layout after
`EP-M3`. Verus leaves a `.verus/` directory in the worktree and a rustup
toolchain on the host; both may be removed when the work ends.

## Artefacts and notes

### EP-M0 results on 29 December 2026

All three probes support proceeding. Source and manifests match `f535f24` after
removing the temporary changes. The implementation branch starts at the
approved plan revision `a93fcb0`. Keep the core independent of the optional
adapter features in issue #255. Reconcile those features before integration.
Issue #257 tracks the additional bounded comparison check under #268 outside
the D9 milestone.

The shared installer and runner used the full revision in "Owner decisions".
The model reversed the little-endian bytes from `vstd::bytes` and applied
`lemma_auto_spec_u64_to_from_le_bytes` to establish length and injectivity. The
frame proof recovered the tag, eight length bytes, payload and suffix from
equal concatenations, with each payload length bounded by `u64::MAX`. Replacing
the tag with a constant made the first-byte assertion fail. Production
correspondence remains unverified until `EP-M2`.

```plaintext
$ prover-tools verus install --repo-root .
Installed Verus 0.2026.12.20.7c69201
$ prover-tools verus run --repo-root . --proof-file probe.rs
verification results:: 2 verified, 0 errors
Elapsed 5.92 seconds, maximum resident set 347476 KiB
$ prover-tools verus run --repo-root . --proof-file omitted_tag.rs
verification results:: 1 verified, 1 errors
$ cargo tree --offline -i digest@0.11.3
digest v0.11.3
├── hmac v0.13.0
├── sha1 v0.11.0
└── sha2 v0.11.1
$ cargo tree --locked --offline -e features -i serde_json
serde_json v1.0.154
```

The dependency excerpts omit transitive paths. An unqualified `digest` was
ambiguous because the graph also contains 0.10.7. Both direct dependencies
resolve to 0.11.3. The application uses the default and `std` JSON features.
The separate build graph includes `unbounded_depth` through `cargo_metadata`.
No application feature change is needed.

### Initial reconnaissance

Reconnaissance observations at `f535f24`, 2026-12-25:

```plaintext
$ cargo tree -e features -i serde_json | head -2
serde_json v1.0.154
├── serde_json feature "default"

$ grep -A1 'name = "digest"' Cargo.lock   # two versions already present
version = "0.10.7"
version = "0.11.3"

$ command -v prover-tools verus
/home/leynos/.local/bin/prover-tools
(verus not installed)

Latest stable Verus release: 0.2026.12.20.7c69201
rust-prover-tools main: 8529fbff81fc4d7f217f694551497abccf64d6b8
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
canonical JSON routine in `payload.rs` is the only JSON canonicalizer. The
field encoder in `src/idempotency/identity/encoding.rs` is the only code that
concatenates identity or fingerprint components; it is private to
`src/idempotency/`, and any new composite that needs unambiguous bytes must go
through it and extend the Verus model in the same change. Consumers call the
public constructors and never assemble bytes themselves.

The following public items must exist at the end of `EP-M4`, re-exported from
`actix_v2a`. Names may be refined only through "Decision log". Unless stated
otherwise, value types derive `Debug`, `Clone`, `PartialEq`, `Eq`, and `Hash`.

```rust
// src/idempotency/identity/segment.rs
pub struct IdentitySegment { /* private; Debug prints length only */ }
impl IdentitySegment {
    pub const MAX_BYTES: usize = 1024;
    pub fn from_uuid(value: Uuid) -> Self;
    pub fn from_text(value: impl AsRef<str>) -> Result<Self, IdentitySegmentError>;
    pub fn as_str(&self) -> &str;
}
pub enum IdentitySegmentError {
    Empty,
    SurroundingWhitespace,
    TooLong { max: usize, actual: usize },
}

// src/idempotency/identity/mod.rs
pub struct OperationScope { /* private */ }
impl OperationScope {
    pub fn tenant(tenant: IdentitySegment) -> Self;
    pub fn principal(principal: IdentitySegment) -> Self;
    pub fn with_principal(self, principal: IdentitySegment) -> Self;
    pub fn legacy_unscoped() -> Self;
    pub fn tenant_segment(&self) -> Option<&IdentitySegment>;
    pub fn principal_segment(&self) -> Option<&IdentitySegment>;
    pub fn is_legacy_unscoped(&self) -> bool;
}

pub struct OperationTarget { /* private */ }
impl OperationTarget {
    pub fn unspecified() -> Self;
    pub fn of(segment: IdentitySegment) -> Self;
    pub fn segment(&self) -> Option<&IdentitySegment>;
}

pub struct OperationIdentity { /* private; no serde */ }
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
    pub fn digest(&self) -> OperationIdentityDigest;
}

// src/idempotency/identity/digest.rs
// Display, FromStr and serde: "v1:<64 lowercase hex>". Also Copy.
pub struct OperationIdentityDigest { /* private */ }
impl OperationIdentityDigest {
    pub const BYTES: usize = 33;
    pub fn encoding_version(&self) -> u8;
    pub fn to_bytes(&self) -> [u8; 33];
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, OperationIdentityDigestError>;
}
pub enum OperationIdentityDigestError {
    Malformed,
    UnsupportedVersion { version: u8 },
}

// src/idempotency/fingerprint/profile.rs
pub struct IntentRevision(u16); // also Copy; new(u16), get()
pub struct FingerprintKeyId(u16); // also Copy; new(u16), get()
// Display, FromStr and serde: the canonical text form.
pub struct FingerprintProfile { /* private */ }
impl FingerprintProfile {
    pub fn legacy() -> Self;
    pub fn is_legacy(&self) -> bool;
    pub fn is_recognized(&self) -> bool;
    pub fn revision(&self) -> Option<IntentRevision>;
    pub fn key_id(&self) -> Option<FingerprintKeyId>;
}
pub enum FingerprintProfileError { Malformed, TooLong { max: usize, actual: usize } }

// src/idempotency/fingerprint/key.rs
// No Clone, PartialEq, Display or serde. Debug prints the key identifier only.
pub struct FingerprintKey { /* private */ }
impl FingerprintKey {
    pub const MIN_BYTES: usize = 32;
    pub fn new(id: FingerprintKeyId, material: &[u8]) -> Result<Self, FingerprintKeyError>;
    pub fn id(&self) -> FingerprintKeyId;
}
pub enum FingerprintKeyError { TooShort { min: usize, actual: usize } }

// src/idempotency/fingerprint/mod.rs
// serde: {"profile": "<text>", "digest": "<64 lowercase hex>"}.
// Debug prints the profile and the first four digest bytes.
pub struct RequestFingerprint { /* private */ }
impl RequestFingerprint {
    pub fn from_stored_parts(profile: FingerprintProfile, digest: [u8; 32]) -> Self;
    pub fn from_legacy_payload_hash(hash: &PayloadHash) -> Self;
    pub fn profile(&self) -> &FingerprintProfile;
    pub fn digest(&self) -> &[u8; 32];
    pub fn compare(&self, incoming: &Self) -> FingerprintComparison;
}

#[must_use]
pub enum FingerprintComparison {
    Match,
    PayloadConflict,
    ProfileMismatch { stored: FingerprintProfile, incoming: FingerprintProfile },
}
impl FingerprintComparison {
    pub fn is_match(&self) -> bool;
}

// No Clone or PartialEq, because it may hold a key.
pub struct RequestFingerprinter { /* private */ }
impl RequestFingerprinter {
    pub fn sha256_v1(revision: IntentRevision) -> Self;
    pub fn hmac_sha256_v1(revision: IntentRevision, key: FingerprintKey) -> Self;
    pub fn profile(&self) -> &FingerprintProfile;
    pub fn fingerprint(
        &self,
        identity: &OperationIdentity,
        intent: &serde_json::Value,
    ) -> Result<RequestFingerprint, FingerprintError>;
}
pub enum FingerprintError { Canonicalization }

pub struct FingerprinterSet { /* private */ }
impl FingerprinterSet {
    pub fn new(current: RequestFingerprinter) -> Self;
    pub fn with_verifier(self, verifier: RequestFingerprinter) -> Self;
    pub fn current(&self) -> &RequestFingerprinter;
    pub fn for_profile(&self, profile: &FingerprintProfile) -> Option<&RequestFingerprinter>;
}

// src/idempotency/fingerprint/self_test.rs
pub fn fingerprint_self_test() -> Result<(), FingerprintSelfTestError>;
pub enum FingerprintSelfTestError { VectorMismatch { vector: &'static str } }
```

Error enums derive `thiserror::Error`, `Debug`, `Clone`, `PartialEq`, and `Eq`,
carry no payload bytes, key material, or segment text, and stay small. `Debug`
for `OperationIdentity` and `OperationScope` shows structure and segment
lengths, never segment text.

The canonical text form of a profile is
`<algorithm>[;r=<revision>][;k=<key id>]`, at most 128 bytes, where
`<algorithm>` is 1 to 64 characters of lowercase ASCII letters, digits, and
hyphens, and the numbers are decimal `u16` values without leading zeros. The
recognized forms are `legacy-sha256-canonical-json`,
`sha256-canonical-json-v1;r=<revision>`, and
`hmac-sha256-canonical-json-v1;r=<revision>;k=<key id>`. Text that fits the
grammar but is not one of these parses as an unrecognized profile and is
written back unchanged. Text that does not fit the grammar is `Malformed`.

`OperationScope::principal(p)` followed by `with_principal(q)` replaces `p`.
`OperationScope::legacy_unscoped().with_principal(p)` yields a principal scope
without the legacy marker. Revision 0 is valid. The legacy profile has no
revision and no key identifier.

## Owner decisions

On 29 December 2026 the owner approved items 1–4, including `hmac` 0.13.0. No
optional `zeroize` dependency is assumed. ADR 0003 remains proposed overall.
The owner separately confirmed the December release and digest in item 5 and
approved weekly and encoder or model pull-request checks on GitHub-hosted
Ubuntu in item 6. Item 7 remains a completion gate.

Follow [Chutoro's local targets][chutoro-targets] and
[proof workflow][chutoro-ci] for the shared installer and runner. Use the
Netsuke actions in `EP-M2` with `leynos/rust-prover-tools` at
`8529fbff81fc4d7f217f694551497abccf64d6b8`. Keep the version and checksum in
the consuming repository. Use the solver bundled in the verified archive.
Chutoro's runner placement and its older Verus release are specific to that
repository.

[chutoro-targets]: https://github.com/leynos/chutoro/blob/a7cb404b5d34185c7770137eddfaf37bb77cd11a/Makefile#L128-L150
[chutoro-ci]: https://github.com/leynos/chutoro/blob/a7cb404b5d34185c7770137eddfaf37bb77cd11a/.github/workflows/ci.yml#L401-L448

The following list records the original decision requests.

1. Approve this plan, or request changes. Expected result: a reply stating
   approval; the status line then becomes `APPROVED`.
2. Authorize the runtime dependency `hmac = "0.13.0"`, or choose the D5
   fallback and accept that the threat-model bullet is only partly discharged.
   Optionally authorize `zeroize` so key material is cleared on drop.
3. Accept decisions D1 to D6 and D14 as the resolution of ADR 0003's identity
   and fingerprint questions. ADR 0003 stays "Proposed" overall.
4. Confirm that Verus is wanted now (D7), or choose deferral, in which case
   `EP-M2` keeps only the model-to-code tests and a follow-up issue tracks the
   proof.
5. Provide or confirm the Verus pin. Action: download
   `verus-0.2026.12.20.7c69201-x86-linux.zip` from the Verus releases page, run
   `sha256sum` on it, and confirm the digest to be committed in
   `tools/verus/SHA256SUMS`. Expected result:
   `prover-tools verus install --repo-root .` exits 0. Upstream publishes no
   checksum, so this is trust on first use and is the owner's call.
6. Confirm the proof workflow may use a hosted runner on a weekly schedule
   and on pull requests that touch the encoder or the model.
7. Review the threat model text added to the design document in `EP-M5`
   before the roadmap item is ticked.

The downloaded x86 Linux archive for item 5 matched the GitHub release asset
digest on 29 December 2026. Its SHA-256 is
`eadaef1792343e7bb8c220d63411d228d898085f5a66bca79e15754cf443b365`. This check
establishes agreement with the release host only.

## Revision note

- 2026-12-25: initial draft from reconnaissance at `f535f24`, a survey of
  Wildside, Corbusier, and Mornington, and prior-art research. No
  implementation has started.
- 2026-12-25: revised after a three-reviewer design panel (structure and
  alternatives; contracts and security; verification and failure modes). Two
  reviewers said "proceed with conditions" and one said "revise". API changes:
  one representation per segment with no kind byte; a single optional target in
  place of paths and `collection`/`resource`; scope built with `with_principal`
  so tenant and principal cannot be swapped; a distinct legacy marker field; a
  digest that carries its encoding version; newtype arguments for revisions and
  key identifiers; `from_stored_parts` in place of `from_parts`; no
  `adopt_legacy`, `verify`, or `with_retired`; a `FingerprinterSet` lookup for
  profile upgrades (D14); no boolean helper that could hide a profile mismatch;
  unrecognized profiles parse and never match. Obligations: the model now
  matches production equality, the negative controls were corrected, a control
  that cannot be run here is recorded honestly, and Kani was replaced by a
  decode round-trip property, boundary vectors, a drift contract test, and a
  pull-request proof workflow (D9). Lint expectations for the length prefix are
  pre-authorized (D13). Milestones: the preservation baseline moved to the
  first commit, feature files moved into the milestones whose behaviour they
  specify, and fingerprint work was split in two. The threat model gained the
  unkeyed identity digest, key entropy, zeroization, and legacy rows. Remaining
  scope is unchanged; budgets fell slightly for code and rose for configuration.
