//! Validate the shared ASCII identifier languages without application policy.
//!
//! Normalization is explicit. Call [`normalize_identifier`] before the tenant
//! or underscore-name validators when preserving their existing constructor
//! behaviour. [`validate_canonical_slug`] validates its input exactly as
//! supplied.

use std::fmt;

/// A typed reason that an identifier does not satisfy its selected language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IdentifierValidationError {
    /// The value contains no bytes after any caller-owned normalization.
    Empty,
    /// A canonical slug contains leading or trailing Unicode whitespace.
    NotTrimmed,
    /// The first byte outside the profile's ASCII alphabet.
    InvalidCharacter {
        /// Zero-based byte offset of the invalid character.
        byte_index: usize,
    },
    /// A tenant slug begins or ends with a hyphen.
    BoundaryHyphen,
    /// A tenant slug contains two adjacent hyphens.
    ConsecutiveHyphens,
    /// The value exceeds a profile's storage limit.
    TooLong {
        /// Maximum permitted byte length for the profile.
        maximum_bytes: usize,
    },
}

impl fmt::Display for IdentifierValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("identifier is empty"),
            Self::NotTrimmed => formatter.write_str("identifier is not trimmed"),
            Self::InvalidCharacter { byte_index } => {
                write!(formatter, "invalid identifier byte at offset {byte_index}")
            }
            Self::BoundaryHyphen => formatter.write_str("slug begins or ends with a hyphen"),
            Self::ConsecutiveHyphens => formatter.write_str("slug contains consecutive hyphens"),
            Self::TooLong { maximum_bytes } => {
                write!(formatter, "identifier exceeds {maximum_bytes} bytes")
            }
        }
    }
}

impl std::error::Error for IdentifierValidationError {}

/// Trim Unicode whitespace and lowercase ASCII letters in an identifier.
///
/// Non-ASCII characters are preserved for the following validator to reject.
/// No compatibility folding or transliteration is performed.
///
/// # Examples
///
/// ```
/// use actix_v2a::ascii_identifier::normalize_identifier;
///
/// assert_eq!(
///     normalize_identifier("  Codex_CLI  "),
///     "codex_cli",
///     "ASCII lowercase and trimming should be applied"
/// );
/// ```
#[must_use]
pub fn normalize_identifier(value: &str) -> String { value.trim().to_ascii_lowercase() }

/// Validate the canonical lowercase slug language used by Wildside.
///
/// The input must already be trimmed. Lowercase ASCII letters, digits and
/// hyphens are accepted. Leading, trailing and repeated hyphens are allowed,
/// and this profile has no length limit.
///
/// # Examples
///
/// ```
/// use actix_v2a::ascii_identifier::validate_canonical_slug;
///
/// assert!(
///     validate_canonical_slug("family-friendly").is_ok(),
///     "a lowercase hyphenated slug should pass"
/// );
/// assert!(
///     validate_canonical_slug("family--friendly").is_ok(),
///     "the canonical slug profile allows repeated hyphens"
/// );
/// assert!(
///     validate_canonical_slug("Family-Friendly").is_err(),
///     "uppercase letters are not canonical"
/// );
/// ```
#[must_use]
pub fn validate_canonical_slug(value: &str) -> Result<(), IdentifierValidationError> {
    validate_canonical_slug_bytes(value.as_bytes(), value.trim() == value)
}

fn validate_canonical_slug_bytes(
    value: &[u8],
    is_trimmed: bool,
) -> Result<(), IdentifierValidationError> {
    if value.is_empty() {
        return Err(IdentifierValidationError::Empty);
    }
    if !is_trimmed {
        return Err(IdentifierValidationError::NotTrimmed);
    }

    validate_bytes(value, IdentifierAlphabet::Slug)
}

/// Validate a normalized tenant slug.
///
/// The caller performs trimming and ASCII lowercasing first with
/// [`normalize_identifier`]. This validator accepts 1–63 bytes of lowercase
/// ASCII letters and digits, with non-repeated hyphens only between
/// alphanumeric characters.
///
/// # Examples
///
/// ```
/// use actix_v2a::ascii_identifier::{normalize_identifier, validate_tenant_slug};
///
/// let tenant = normalize_identifier(" My-Tenant ");
/// assert!(
///     validate_tenant_slug(&tenant).is_ok(),
///     "a normalized tenant slug should pass"
/// );
/// assert!(
///     validate_tenant_slug("My-Tenant").is_err(),
///     "the validator does not normalize input"
/// );
/// ```
#[must_use]
pub fn validate_tenant_slug(value: &str) -> Result<(), IdentifierValidationError> {
    validate_tenant_slug_bytes(value.as_bytes())
}

fn validate_tenant_slug_bytes(value: &[u8]) -> Result<(), IdentifierValidationError> {
    if value.is_empty() {
        return Err(IdentifierValidationError::Empty);
    }

    validate_bytes(value, IdentifierAlphabet::Slug)?;

    if value.first() == Some(&b'-') || value.last() == Some(&b'-') {
        return Err(IdentifierValidationError::BoundaryHyphen);
    }
    if value
        .windows(2)
        .any(|pair| pair.first() == Some(&b'-') && pair.get(1) == Some(&b'-'))
    {
        return Err(IdentifierValidationError::ConsecutiveHyphens);
    }
    if value.len() > TENANT_SLUG_MAX_BYTES {
        return Err(IdentifierValidationError::TooLong {
            maximum_bytes: TENANT_SLUG_MAX_BYTES,
        });
    }

    Ok(())
}

/// Validate a normalized backend or MCP server name.
///
/// The caller performs trimming and ASCII lowercasing first with
/// [`normalize_identifier`]. This validator accepts 1–100 bytes from the
/// lowercase ASCII letters, digits and underscore alphabet.
///
/// # Examples
///
/// ```
/// use actix_v2a::ascii_identifier::{normalize_identifier, validate_underscore_name};
///
/// let name = normalize_identifier(" Codex_CLI ");
/// assert!(
///     validate_underscore_name(&name).is_ok(),
///     "a normalized underscore name should pass"
/// );
/// assert!(
///     validate_underscore_name("Codex_CLI").is_err(),
///     "the validator does not normalize input"
/// );
/// ```
#[must_use]
pub fn validate_underscore_name(value: &str) -> Result<(), IdentifierValidationError> {
    validate_underscore_name_bytes(value.as_bytes())
}

fn validate_underscore_name_bytes(value: &[u8]) -> Result<(), IdentifierValidationError> {
    if value.is_empty() {
        return Err(IdentifierValidationError::Empty);
    }

    validate_bytes(value, IdentifierAlphabet::UnderscoreName)?;
    if value.len() > NAME_MAX_BYTES {
        return Err(IdentifierValidationError::TooLong {
            maximum_bytes: NAME_MAX_BYTES,
        });
    }

    Ok(())
}

const TENANT_SLUG_MAX_BYTES: usize = 63;
const NAME_MAX_BYTES: usize = 100;

#[derive(Clone, Copy)]
enum IdentifierAlphabet {
    Slug,
    UnderscoreName,
}

fn validate_bytes(
    value: &[u8],
    alphabet: IdentifierAlphabet,
) -> Result<(), IdentifierValidationError> {
    for (byte_index, byte) in value.iter().copied().enumerate() {
        let is_allowed = match alphabet {
            IdentifierAlphabet::Slug => is_slug_byte(byte),
            IdentifierAlphabet::UnderscoreName => is_name_byte(byte),
        };
        if !is_allowed {
            return Err(IdentifierValidationError::InvalidCharacter { byte_index });
        }
    }

    Ok(())
}

fn is_slug_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod kani_proofs;
