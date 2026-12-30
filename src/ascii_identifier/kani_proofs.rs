//! Bounded proofs that the production byte scanners match the profile rules.

use super::{
    IdentifierAlphabet,
    IdentifierValidationError as Error,
    validate_canonical_slug_bytes,
    validate_tenant_slug_bytes,
    validate_underscore_name_bytes,
};

#[kani::proof]
fn every_byte_matches_the_ascii_alphabets() {
    let byte: u8 = kani::any();
    let slug_allowed = super::is_slug_byte(byte);
    let name_allowed = super::is_name_byte(byte);
    let slug_oracle =
        (byte >= b'a' && byte <= b'z') || (byte >= b'0' && byte <= b'9') || byte == b'-';
    let name_oracle =
        (byte >= b'a' && byte <= b'z') || (byte >= b'0' && byte <= b'9') || byte == b'_';
    assert!(
        slug_allowed == slug_oracle,
        "slug byte class must match the ASCII alphabet",
    );
    assert!(
        name_allowed == name_oracle,
        "name byte class must match the ASCII alphabet",
    );
}

#[kani::proof]
#[kani::unwind(102)]
fn bounded_strings_match_profile_results_and_failure_order() {
    let bytes: [u8; 101] = kani::any();
    let length: usize = kani::any();
    let is_trimmed: bool = kani::any();
    kani::assume(length <= bytes.len());
    let candidate = match bytes.get(..length) {
        Some(candidate) => candidate,
        None => {
            assert!(false, "the assumed byte length must fit its backing array");
            return;
        }
    };

    assert!(
        validate_canonical_slug_bytes(candidate, is_trimmed)
            == reference_canonical_slug(candidate, is_trimmed),
        "canonical slug should preserve empty, trim, then byte failure order",
    );
    assert!(
        validate_tenant_slug_bytes(candidate) == reference_tenant_slug(candidate),
        "tenant slug should preserve byte, boundary, repetition, then length order",
    );
    assert!(
        validate_underscore_name_bytes(candidate) == reference_underscore_name(candidate),
        "underscore name should preserve byte then length failure order",
    );
}

fn reference_canonical_slug(value: &[u8], is_trimmed: bool) -> Result<(), Error> {
    if value.is_empty() {
        return Err(Error::Empty);
    }
    if !is_trimmed {
        return Err(Error::NotTrimmed);
    }
    reference_allowed_bytes(value, IdentifierAlphabet::Slug)
}

fn reference_tenant_slug(value: &[u8]) -> Result<(), Error> {
    if value.is_empty() {
        return Err(Error::Empty);
    }
    reference_allowed_bytes(value, IdentifierAlphabet::Slug)?;
    if value.first() == Some(&b'-') || value.last() == Some(&b'-') {
        return Err(Error::BoundaryHyphen);
    }
    if value.windows(2).any(|pair| pair == b"--") {
        return Err(Error::ConsecutiveHyphens);
    }
    if value.len() > 63 {
        return Err(Error::TooLong { maximum_bytes: 63 });
    }
    Ok(())
}

fn reference_underscore_name(value: &[u8]) -> Result<(), Error> {
    if value.is_empty() {
        return Err(Error::Empty);
    }
    reference_allowed_bytes(value, IdentifierAlphabet::UnderscoreName)?;
    if value.len() > 100 {
        return Err(Error::TooLong { maximum_bytes: 100 });
    }
    Ok(())
}

fn reference_allowed_bytes(value: &[u8], alphabet: IdentifierAlphabet) -> Result<(), Error> {
    for (byte_index, byte) in value.iter().copied().enumerate() {
        let is_allowed = match alphabet {
            IdentifierAlphabet::Slug => is_reference_slug_byte(byte),
            IdentifierAlphabet::UnderscoreName => is_reference_name_byte(byte),
        };
        if !is_allowed {
            return Err(Error::InvalidCharacter { byte_index });
        }
    }
    Ok(())
}

fn is_reference_slug_byte(byte: u8) -> bool { matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-') }

fn is_reference_name_byte(byte: u8) -> bool { matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_') }
