//! Unit and property tests for the shared identifier profiles.

use proptest::prelude::*;

use super::{
    IdentifierValidationError as Error,
    normalize_identifier,
    validate_canonical_slug,
    validate_tenant_slug,
    validate_underscore_name,
};
use crate::test_support::ASCII_IDENTIFIER_VECTORS;

#[test]
fn shared_vectors_preserve_each_consumer_language() {
    for vector in ASCII_IDENTIFIER_VECTORS {
        assert_eq!(
            normalize_identifier(vector.input),
            vector.normalized,
            "normalization vector {} should be stable",
            vector.name,
        );
        assert_eq!(
            validate_canonical_slug(vector.input),
            vector.canonical_slug,
            "canonical slug vector {} should retain its result",
            vector.name,
        );
        assert_eq!(
            validate_tenant_slug(&normalize_identifier(vector.input)),
            vector.tenant_slug,
            "tenant slug vector {} should retain its result",
            vector.name,
        );
        assert_eq!(
            validate_underscore_name(&normalize_identifier(vector.input)),
            vector.underscore_name,
            "underscore name vector {} should retain its result",
            vector.name,
        );
    }
}

proptest! {
    #[test]
    fn normalization_is_idempotent(value in any::<String>()) {
        let once = normalize_identifier(&value);
        let twice = normalize_identifier(&once);
        prop_assert_eq!(
            twice,
            once,
            "trim and ASCII lowercase normalization should be idempotent",
        );
    }

    #[test]
    fn validators_match_character_based_oracles(value in any::<String>()) {
        prop_assert_eq!(
            validate_canonical_slug(&value),
            reference_canonical_slug(&value),
            "canonical slug scan should match the character oracle",
        );

        let normalized = normalize_identifier(&value);
        prop_assert_eq!(
            validate_tenant_slug(&normalized),
            reference_tenant_slug(&normalized),
            "tenant slug scan should match the character oracle",
        );
        prop_assert_eq!(
            validate_underscore_name(&normalized),
            reference_underscore_name(&normalized),
            "underscore name scan should match the character oracle",
        );

        if validate_tenant_slug(&normalized).is_ok() {
            prop_assert!(
                validate_canonical_slug(&normalized).is_ok(),
                "every normalized tenant slug should be a canonical slug",
            );
        }
    }
}

fn reference_canonical_slug(value: &str) -> Result<(), Error> {
    if value.is_empty() {
        return Err(Error::Empty);
    }
    if value.trim() != value {
        return Err(Error::NotTrimmed);
    }
    for (byte_index, character) in value.char_indices() {
        if !(character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-') {
            return Err(Error::InvalidCharacter { byte_index });
        }
    }
    Ok(())
}

fn reference_tenant_slug(value: &str) -> Result<(), Error> {
    if value.is_empty() {
        return Err(Error::Empty);
    }
    for (byte_index, character) in value.char_indices() {
        if !(character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-') {
            return Err(Error::InvalidCharacter { byte_index });
        }
    }
    if value.starts_with('-') || value.ends_with('-') {
        return Err(Error::BoundaryHyphen);
    }
    if value.contains("--") {
        return Err(Error::ConsecutiveHyphens);
    }
    if value.len() > 63 {
        return Err(Error::TooLong { maximum_bytes: 63 });
    }
    Ok(())
}

fn reference_underscore_name(value: &str) -> Result<(), Error> {
    if value.is_empty() {
        return Err(Error::Empty);
    }
    for (byte_index, character) in value.char_indices() {
        if !(character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_') {
            return Err(Error::InvalidCharacter { byte_index });
        }
    }
    if value.len() > 100 {
        return Err(Error::TooLong { maximum_bytes: 100 });
    }
    Ok(())
}
