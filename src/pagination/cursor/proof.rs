//! Bounded checks for the cursor token limit and wire direction classifier.

use super::{
    Direction,
    DirectionTag,
    MAX_CURSOR_TOKEN_LEN,
    direction_for_tag,
    token_exceeds_limit,
};

#[kani::proof]
#[kani::unwind(2)]
fn cursor_token_limit_is_inclusive() {
    let token_len: usize = kani::any();
    let rejected = token_exceeds_limit(token_len);
    if token_len <= MAX_CURSOR_TOKEN_LEN {
        kani::assert(!rejected, "tokens at or below the size limit are accepted");
    } else {
        kani::assert(rejected, "tokens above the size limit are rejected");
    }
    kani::cover!(token_len == MAX_CURSOR_TOKEN_LEN, "exactly the token limit");
    kani::cover!(
        token_len == MAX_CURSOR_TOKEN_LEN + 1,
        "one byte above the token limit"
    );
}

#[kani::proof]
fn cursor_direction_tags_have_the_shared_classification() {
    let tag: DirectionTag = kani::any();
    let decoded = direction_for_tag(tag);
    match tag {
        DirectionTag::Absent | DirectionTag::Next => kani::assert(
            decoded == Some(Direction::Next),
            "an omitted or Next direction resolves to Next",
        ),
        DirectionTag::Prev => kani::assert(
            decoded == Some(Direction::Prev),
            "a Prev direction resolves to Prev",
        ),
        DirectionTag::Null | DirectionTag::Unsupported => kani::assert(
            decoded.is_none(),
            "explicit null and unsupported values remain errors",
        ),
    }
}
