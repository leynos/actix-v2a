//! Bounded checks for the shared page-limit normalization contract.

use super::{DEFAULT_LIMIT, MAX_LIMIT, PageParamsError, normalize_limit};

#[kani::proof]
fn normalized_page_limits_are_valid_and_match_the_requested_value() {
    let requested: Option<usize> = kani::any();
    let result = normalize_limit(requested);
    match requested {
        None => kani::assert(
            result == Ok(DEFAULT_LIMIT),
            "an omitted limit uses the shared default",
        ),
        Some(0) => kani::assert(
            result == Err(PageParamsError::InvalidLimit),
            "a zero limit is rejected",
        ),
        Some(value) => {
            let expected = value.min(MAX_LIMIT);
            kani::assert(
                result == Ok(expected),
                "positive limits clamp only at the shared maximum",
            );
            kani::assert(
                expected > 0 && expected <= MAX_LIMIT,
                "every accepted limit is in the public range",
            );
        }
    }
}
