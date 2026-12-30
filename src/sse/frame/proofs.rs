//! Bounded proofs for production SSE newline normalization and field output.

use super::{append_sse_lines, normalize_newlines};

#[kani::proof]
#[kani::unwind(6)]
fn normalization_is_idempotent_and_fields_preserve_boundaries() {
    let bytes: [u8; 4] = kani::any();
    let mut input = String::new();
    for byte in bytes {
        input.push(char::from(byte));
    }

    let mut expected_breaks = 0;
    let mut previous_was_carriage_return = false;
    for byte in bytes {
        match byte {
            b'\r' => {
                expected_breaks += 1;
                previous_was_carriage_return = true;
            }
            b'\n' => {
                if !previous_was_carriage_return {
                    expected_breaks += 1;
                }
                previous_was_carriage_return = false;
            }
            _ => previous_was_carriage_return = false,
        }
    }

    let normalized = normalize_newlines(&input);
    assert!(
        !normalized.contains('\r'),
        "normalized input must not retain carriage returns"
    );
    assert_eq!(
        normalize_newlines(normalized.as_ref()).as_ref(),
        normalized.as_ref(),
        "normalizing already normalized text must be idempotent"
    );

    let mut frame_lines = String::new();
    append_sse_lines(&mut frame_lines, "data:", &input);
    assert_eq!(
        frame_lines.lines().count(),
        expected_breaks + 1,
        "each normalized logical line must produce exactly one data field"
    );
    assert!(
        frame_lines.lines().all(|line| line.starts_with("data:")),
        "normalization must not create non-data field boundaries"
    );
}
