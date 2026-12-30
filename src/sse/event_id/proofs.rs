//! Bounded proofs for production event identifier validation.

use super::{EventId, EventIdValidationError};

#[kani::proof]
#[kani::unwind(8)]
fn validation_matches_empty_and_forbidden_byte_rules() {
    let bytes: [u8; 3] = kani::any();
    let included: [bool; 3] = kani::any();
    let mut input = String::new();
    for (byte, should_include) in bytes.iter().zip(included) {
        if should_include {
            input.push(char::from(*byte));
        }
    }

    let is_empty = included.iter().all(|should_include| !should_include);
    let contains_forbidden_byte = bytes
        .iter()
        .zip(included)
        .any(|(byte, should_include)| should_include && matches!(byte, b'\r' | b'\n' | b'\0'));
    let expected = if is_empty {
        Err(EventIdValidationError::Empty)
    } else if contains_forbidden_byte {
        Err(EventIdValidationError::ForbiddenCharacter)
    } else {
        Ok(())
    };

    match (EventId::try_from(input.clone()), expected) {
        (Err(actual), Err(expected)) => assert_eq!(
            actual, expected,
            "the validator should report the specified invalid-input category"
        ),
        (Ok(identifier), Ok(())) => {
            assert_eq!(
                identifier.as_str(),
                input,
                "accepted identifiers must preserve their exact input"
            );
            let round_trip = EventId::try_from(identifier.as_str().to_owned());
            assert_eq!(
                round_trip,
                Ok(identifier),
                "accepted identifiers must remain valid after string conversion"
            );
        }
        (Err(actual), Ok(())) => {
            panic!("valid input was rejected with {actual:?}");
        }
        (Ok(identifier), Err(expected)) => {
            panic!("invalid input was accepted as {identifier:?}, expected {expected:?}");
        }
    }
}
