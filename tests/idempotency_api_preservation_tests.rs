//! Pin the legacy idempotency API and serialized forms before adding scoped identities.

use actix_v2a::{
    Error, IDEMPOTENCY_CONFLICT_MESSAGE, IDEMPOTENCY_KEY_HEADER, IdempotencyKey,
    IdempotencyKeyValidationError, IdempotencyLookupQuery, IdempotencyLookupResult,
    IdempotencyRecord, MutationType, MutationTypeValidationError, PayloadHash, PayloadHashError,
    ReplayMetadata, ResponseSnapshot, canonicalize_and_hash, extract_idempotency_key,
    map_idempotency_key_error,
};
use actix_web::http::header::HeaderMap;
use googletest::prelude::{assert_that, eq};
use rstest::rstest;
use serde_json::{Value, json};
use uuid::Uuid;

/// Check crate-root exports from a downstream caller.
#[test]
fn legacy_signatures_are_preserved() {
    let _: fn(String) -> Result<IdempotencyKey, IdempotencyKeyValidationError> =
        IdempotencyKey::new;
    let _: fn(Uuid) -> IdempotencyKey = IdempotencyKey::from_uuid;
    let _: fn() -> IdempotencyKey = IdempotencyKey::random;
    let _: fn(&IdempotencyKey) -> &Uuid = IdempotencyKey::as_uuid;
    let _: fn(String) -> Result<MutationType, MutationTypeValidationError> = MutationType::new;
    let _: fn(&MutationType) -> &str = MutationType::as_str;
    let _: fn([u8; 32]) -> PayloadHash = PayloadHash::from_bytes;
    let _: fn(&[u8]) -> Result<PayloadHash, PayloadHashError> = PayloadHash::try_from_bytes;
    let _: fn(&PayloadHash) -> &[u8; 32] = PayloadHash::as_bytes;
    let _: fn(&PayloadHash) -> String = PayloadHash::to_hex;
    let _: fn(&Value) -> Result<PayloadHash, PayloadHashError> = canonicalize_and_hash;
    let _: fn(u16, Value) -> ResponseSnapshot = ResponseSnapshot::new;
    let _: fn(IdempotencyKey, MutationType, PayloadHash, ResponseSnapshot) -> IdempotencyRecord =
        IdempotencyRecord::new;
    let _: fn(IdempotencyKey, MutationType, PayloadHash) -> IdempotencyLookupQuery =
        IdempotencyLookupQuery::new;
    let _: fn(IdempotencyRecord, &PayloadHash) -> IdempotencyLookupResult =
        IdempotencyLookupResult::classify;
    let _: fn() -> ReplayMetadata = ReplayMetadata::fresh;
    let _: fn() -> ReplayMetadata = ReplayMetadata::replayed;
    let _: fn(&HeaderMap) -> Result<Option<IdempotencyKey>, IdempotencyKeyValidationError> =
        extract_idempotency_key;
    let _: fn(&IdempotencyKeyValidationError) -> Error = map_idempotency_key_error;
    assert_that!(IDEMPOTENCY_KEY_HEADER, eq("Idempotency-Key"));
    assert_that!(
        IDEMPOTENCY_CONFLICT_MESSAGE,
        eq("idempotency key reuse with different payload")
    );
}

/// Independent SHA-256 vectors use compact JSON with recursively sorted keys.
#[rstest]
#[case::null(
    Value::Null,
    "74234e98afe7498fb5daf1f36ac2d78acc339464f950703b8c019892f982b90b"
)]
#[case::nested(json!({"z": 1, "a": [{"b": true, "a": "café"}, 2]}), "72773a48b60a8a356711cba192db8143fd6b740f21c912639d68e65bbb224224")]
#[case::array(json!([2, 1]), "af1a1fc110b6094c48582b0ef83553cb7908d7a4365424eef28e76ef6c88d630")]
fn legacy_payload_bytes_are_stable(
    #[case] input: Value,
    #[case] expected: &str,
) -> anyhow::Result<()> {
    let digest = canonicalize_and_hash(&input)?;
    pretty_assertions::assert_eq!(
        digest.to_hex(),
        expected,
        "legacy digest changed for {input}"
    );
    Ok(())
}

/// Keep field order and enum tags visible in persisted JSON.
#[test]
fn legacy_json_is_stable() -> anyhow::Result<()> {
    let key = IdempotencyKey::new("01234567-89ab-4cde-8fab-0123456789ab")?;
    let mutation = MutationType::new("route.create")?;
    let hash = PayloadHash::from_bytes([0x5a; 32]);
    let response = ResponseSnapshot::new(201, json!({"created": true}));
    let record = IdempotencyRecord::new(key, mutation, hash, response);
    let matching = IdempotencyLookupResult::classify(record.clone(), &record.payload_hash);
    let conflicting =
        IdempotencyLookupResult::classify(record.clone(), &PayloadHash::from_bytes([0; 32]));
    let forms = (
        &record.key,
        &record.mutation_type,
        &record.payload_hash,
        &record.response,
        &record,
        IdempotencyLookupResult::NotFound,
        matching,
        conflicting,
        ReplayMetadata::fresh(),
        ReplayMetadata::replayed(),
    );
    insta::assert_snapshot!(
        "legacy_idempotency_json",
        serde_json::to_string_pretty(&forms)?
    );
    Ok(())
}
