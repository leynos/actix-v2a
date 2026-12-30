//! Typed reusable test data for the shared identifier contracts.

use crate::ascii_identifier::IdentifierValidationError;

const TENANT_SLUG_AT_LIMIT: &str = concat!(
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaa",
);
const TENANT_SLUG_OVER_LIMIT: &str = concat!(
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaa",
);
const NAME_AT_LIMIT: &str = concat!(
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaa",
);
const NAME_OVER_LIMIT: &str = concat!(
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaa",
);

/// One input and its expected result in each shared identifier profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AsciiIdentifierVector {
    /// Short description for assertion diagnostics.
    pub name: &'static str,
    /// Original application input.
    pub input: &'static str,
    /// Result after trimming Unicode whitespace and lowercasing ASCII letters.
    pub normalized: &'static str,
    /// Wildside's exact, canonical lowercase slug result.
    pub canonical_slug: Result<(), IdentifierValidationError>,
    /// Corbusier's normalized tenant slug result.
    pub tenant_slug: Result<(), IdentifierValidationError>,
    /// Corbusier's normalized backend and MCP server name result.
    pub underscore_name: Result<(), IdentifierValidationError>,
}

/// Shared input corpus for Wildside, tenant, backend and MCP name adapters.
///
/// Enable the `test-support` Cargo feature in consumer development
/// dependencies to use these cases in adapter tests. The corpus preserves
/// validation outcomes and normalization without introducing consumer types.
pub const ASCII_IDENTIFIER_VECTORS: &[AsciiIdentifierVector] = &[
    AsciiIdentifierVector {
        name: "empty input",
        input: "",
        normalized: "",
        canonical_slug: Err(IdentifierValidationError::Empty),
        tenant_slug: Err(IdentifierValidationError::Empty),
        underscore_name: Err(IdentifierValidationError::Empty),
    },
    AsciiIdentifierVector {
        name: "whitespace only",
        input: " \t",
        normalized: "",
        canonical_slug: Err(IdentifierValidationError::NotTrimmed),
        tenant_slug: Err(IdentifierValidationError::Empty),
        underscore_name: Err(IdentifierValidationError::Empty),
    },
    AsciiIdentifierVector {
        name: "trimmed mixed case",
        input: "  Tenant_Name  ",
        normalized: "tenant_name",
        canonical_slug: Err(IdentifierValidationError::NotTrimmed),
        tenant_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
        underscore_name: Ok(()),
    },
    AsciiIdentifierVector {
        name: "mixed case without whitespace",
        input: "Family-Friendly",
        normalized: "family-friendly",
        canonical_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 0 }),
        tenant_slug: Ok(()),
        underscore_name: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
    },
    AsciiIdentifierVector {
        name: "leading hyphen",
        input: "-tenant",
        normalized: "-tenant",
        canonical_slug: Ok(()),
        tenant_slug: Err(IdentifierValidationError::BoundaryHyphen),
        underscore_name: Err(IdentifierValidationError::InvalidCharacter { byte_index: 0 }),
    },
    AsciiIdentifierVector {
        name: "hyphen only",
        input: "-",
        normalized: "-",
        canonical_slug: Ok(()),
        tenant_slug: Err(IdentifierValidationError::BoundaryHyphen),
        underscore_name: Err(IdentifierValidationError::InvalidCharacter { byte_index: 0 }),
    },
    AsciiIdentifierVector {
        name: "consecutive hyphens",
        input: "a--b",
        normalized: "a--b",
        canonical_slug: Ok(()),
        tenant_slug: Err(IdentifierValidationError::ConsecutiveHyphens),
        underscore_name: Err(IdentifierValidationError::InvalidCharacter { byte_index: 1 }),
    },
    AsciiIdentifierVector {
        name: "trailing hyphen before repeated hyphens",
        input: "tenant--",
        normalized: "tenant--",
        canonical_slug: Ok(()),
        tenant_slug: Err(IdentifierValidationError::BoundaryHyphen),
        underscore_name: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
    },
    AsciiIdentifierVector {
        name: "non-ASCII letter",
        input: "café",
        normalized: "café",
        canonical_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 3 }),
        tenant_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 3 }),
        underscore_name: Err(IdentifierValidationError::InvalidCharacter { byte_index: 3 }),
    },
    AsciiIdentifierVector {
        name: "underscore separator",
        input: "tenant_name",
        normalized: "tenant_name",
        canonical_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
        tenant_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
        underscore_name: Ok(()),
    },
    AsciiIdentifierVector {
        name: "slash separator",
        input: "tenant/name",
        normalized: "tenant/name",
        canonical_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
        tenant_slug: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
        underscore_name: Err(IdentifierValidationError::InvalidCharacter { byte_index: 6 }),
    },
    AsciiIdentifierVector {
        name: "tenant slug maximum length",
        input: TENANT_SLUG_AT_LIMIT,
        normalized: TENANT_SLUG_AT_LIMIT,
        canonical_slug: Ok(()),
        tenant_slug: Ok(()),
        underscore_name: Ok(()),
    },
    AsciiIdentifierVector {
        name: "tenant slug over maximum",
        input: TENANT_SLUG_OVER_LIMIT,
        normalized: TENANT_SLUG_OVER_LIMIT,
        canonical_slug: Ok(()),
        tenant_slug: Err(IdentifierValidationError::TooLong { maximum_bytes: 63 }),
        underscore_name: Ok(()),
    },
    AsciiIdentifierVector {
        name: "underscore name maximum length",
        input: NAME_AT_LIMIT,
        normalized: NAME_AT_LIMIT,
        canonical_slug: Ok(()),
        tenant_slug: Err(IdentifierValidationError::TooLong { maximum_bytes: 63 }),
        underscore_name: Ok(()),
    },
    AsciiIdentifierVector {
        name: "underscore name over maximum",
        input: NAME_OVER_LIMIT,
        normalized: NAME_OVER_LIMIT,
        canonical_slug: Ok(()),
        tenant_slug: Err(IdentifierValidationError::TooLong { maximum_bytes: 63 }),
        underscore_name: Err(IdentifierValidationError::TooLong { maximum_bytes: 100 }),
    },
];
