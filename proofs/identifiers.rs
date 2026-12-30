//! Verus model for the shared identifier alphabet scan.
//!
//! The production scanner lives in `src/ascii_identifier.rs`. This standalone
//! model proves that scanning any finite byte sequence accepts exactly when
//! each byte belongs to the selected ASCII alphabet. The model-to-production
//! correspondence is checked by the production-linked Kani harness and Rust
//! property tests; this file does not verify the ordinary Rust function body.

use vstd::prelude::*;

fn main() {}

verus! {

/// A byte accepted by the lowercase ASCII letters, digits and one separator.
pub open spec fn allowed_identifier_byte(byte: u8, separator: u8) -> bool {
    (byte >= b'a' && byte <= b'z')
        || (byte >= b'0' && byte <= b'9')
        || byte == separator
}

/// Executable mirror of the production byte predicate.
fn identifier_byte_is_allowed(byte: u8, separator: u8) -> (allowed: bool)
    ensures
        allowed == allowed_identifier_byte(byte, separator),
{
    (byte >= b'a' && byte <= b'z')
        || (byte >= b'0' && byte <= b'9')
        || byte == separator
}

/// The prefix contains only bytes from the selected identifier alphabet.
pub open spec fn allowed_prefix(
    bytes: Seq<u8>,
    separator: u8,
    end: int,
) -> bool
    recommends
        0 <= end <= bytes.len(),
{
    forall |position: int|
        0 <= position < end
            ==> #[trigger] allowed_identifier_byte(bytes[position], separator)
}

/// Scan an identifier alphabet over the complete byte sequence.
///
/// The separator selects the hyphen profile for slugs or the underscore
/// profile for backend and MCP server names.
pub fn scan_identifier(bytes: &[u8], separator: u8) -> (accepted: bool)
    ensures
        accepted == allowed_prefix(bytes@, separator, bytes@.len() as int),
{
    let mut index: usize = 0;
    let mut accepted = true;

    while index < bytes.len()
        invariant
            index <= bytes.len(),
            accepted == allowed_prefix(bytes@, separator, index as int),
        decreases bytes.len() - index,
    {
        let current_byte = bytes[index];
        accepted = accepted && identifier_byte_is_allowed(current_byte, separator);
        index += 1;
    }

    accepted
}

}
