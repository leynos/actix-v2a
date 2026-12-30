//! Property checks for newline normalization and rendered SSE fields.

use proptest::prelude::*;

use super::{SseFrameError, normalize_newlines, render_comment_frame, render_event_frame};

fn reference_newline_normalization(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

fn rendered_field_values<'a>(frame: &'a str, prefix: &str) -> Option<Vec<&'a str>> {
    let body = frame.strip_suffix("\n\n")?;
    body.split('\n')
        .map(|line| {
            let value = line.strip_prefix(prefix)?;
            Some(value.strip_prefix(' ').unwrap_or(value))
        })
        .collect()
}

fn arbitrary_wire_text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            Just("text".to_owned()),
            Just("café".to_owned()),
            Just("🎉".to_owned()),
            Just("\r".to_owned()),
            Just("\n".to_owned()),
            Just("\r\n".to_owned()),
            Just("\0".to_owned()),
        ],
        0..32,
    )
    .prop_map(|parts| parts.concat())
}

proptest! {
    #[test]
    fn event_data_matches_standard_newline_operations(data in arbitrary_wire_text()) {
        let actual = render_event_frame(None, None, &data);
        if data.contains('\0') {
            prop_assert_eq!(
                actual,
                Err(SseFrameError::InvalidData),
                "event data containing NULL must be rejected"
            );
        } else {
            let frame = actual.expect("valid generated event data should render");
            let normalized = reference_newline_normalization(&data);
            let fields = rendered_field_values(&frame, "data:")
                .expect("rendered frame should contain only data fields");
            prop_assert_eq!(
                fields.join("\n"),
                normalized,
                "event data fields must reconstruct the standard newline normalization"
            );
            prop_assert_eq!(
                fields.len(),
                reference_newline_normalization(&data).split('\n').count(),
                "each logical line including a trailing empty line must have one field"
            );
        }
    }

    #[test]
    fn comment_text_matches_standard_newline_operations(comment in arbitrary_wire_text()) {
        let actual = render_comment_frame(&comment);
        if comment.contains('\0') {
            prop_assert_eq!(
                actual,
                Err(SseFrameError::InvalidComment),
                "comment text containing NULL must be rejected"
            );
        } else {
            let frame = actual.expect("valid generated comment should render");
            let normalized = reference_newline_normalization(&comment);
            let fields = rendered_field_values(&frame, ":")
                .expect("rendered frame should contain only comment fields");
            prop_assert_eq!(
                fields.join("\n"),
                normalized,
                "comment fields must reconstruct the standard newline normalization"
            );
            prop_assert_eq!(
                fields.len(),
                reference_newline_normalization(&comment).split('\n').count(),
                "each logical comment line including a trailing empty line must be retained"
            );
        }
    }
}

#[test]
fn newline_normalization_borrows_inputs_without_carriage_returns() {
    assert!(
        matches!(
            normalize_newlines("first\nsecond"),
            std::borrow::Cow::Borrowed(_)
        ),
        "LF-only input should avoid allocating a normalized copy"
    );
}

#[test]
fn newline_normalization_owns_a_copy_when_carriage_returns_need_conversion() {
    assert!(
        matches!(
            normalize_newlines("first\r\nsecond"),
            std::borrow::Cow::Owned(_)
        ),
        "CRLF input should own the converted normalized copy"
    );
}
