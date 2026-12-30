//! Unit tests for opaque cursor encoding and decoding.

use base64::Engine as _;
use rstest::{fixture, rstest};
use serde::{Deserialize, Serialize, Serializer};

use super::{Cursor, CursorError, Direction, MAX_CURSOR_TOKEN_LEN};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct FixtureKey {
    created_at: String,
    id: String,
}

struct FailingKey;

impl Serialize for FailingKey {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        Err(serde::ser::Error::custom("fixture serialization failed"))
    }
}

#[fixture]
fn fixture_key() -> FixtureKey {
    FixtureKey {
        created_at: "2026-03-22T10:30:00Z".to_owned(),
        id: "8b116c56-0a58-4c55-b7d7-06ee6bbddb8c".to_owned(),
    }
}

const _CONST_CURSOR: Cursor<&str> = Cursor::new("compile-time-test");
const _CONST_DIRECTIONAL_CURSOR: Cursor<&str> =
    Cursor::with_direction("compile-time-test", Direction::Prev);

fn encode_without_padding(cursor: &Cursor<FixtureKey>) -> Result<String, CursorError> {
    cursor.encode()
}

fn encode_with_padding(cursor: &Cursor<FixtureKey>) -> Result<String, CursorError> {
    let payload = serde_json::to_vec(cursor).map_err(|error| CursorError::Serialize {
        message: error.to_string(),
    })?;
    Ok(base64::engine::general_purpose::URL_SAFE.encode(payload))
}

#[rstest]
#[case::unpadded(encode_without_padding)]
#[case::padded(encode_with_padding)]
fn cursor_decodes_successfully(
    fixture_key: FixtureKey,
    #[case] encode: for<'a> fn(&'a Cursor<FixtureKey>) -> Result<String, CursorError>,
) {
    let cursor = Cursor::new(fixture_key);
    let encoded = encode(&cursor).expect("cursor encoding should succeed");

    let decoded = Cursor::<FixtureKey>::decode(&encoded).expect("cursor decoding should succeed");

    assert_eq!(
        decoded, cursor,
        "padded and unpadded encoders should preserve the cursor"
    );
}

#[test]
fn cursor_encode_reports_serialization_failure() {
    let cursor = Cursor::new(FailingKey);

    let result = cursor.encode();

    assert_eq!(
        result,
        Err(CursorError::Serialize {
            message: "fixture serialization failed".to_owned(),
        }),
        "a key serialization failure should retain its error category"
    );
}

#[rstest]
#[case("!!!")]
fn invalid_base64_cursor_fails_decode(#[case] raw_input: &str) {
    let result = Cursor::<FixtureKey>::decode(raw_input);

    assert!(
        matches!(result, Err(CursorError::InvalidBase64 { .. })),
        "invalid base64url should retain its error category"
    );
}

#[test]
fn oversized_cursor_fails_decode_before_base64_decoding() {
    let oversized = "a".repeat(MAX_CURSOR_TOKEN_LEN + 1);

    let result = Cursor::<FixtureKey>::decode(&oversized);

    assert_eq!(
        result,
        Err(CursorError::TokenTooLong {
            max_len: MAX_CURSOR_TOKEN_LEN,
        }),
        "oversized input should fail before base64 decoding"
    );
}

#[rstest]
#[case(
    r#"{"key":{"created_at":"2026-03-22T10:30:00Z","id":"test-id"},"dir":"Sideways"}"#,
    "Sideways"
)]
#[case(
    r#"{"key":{"created_at":"2026-03-22T10:30:00Z","id":"test-id"},"dir":123}"#,
    "123"
)]
#[case(
    r#"{"key":{"created_at":"2026-03-22T10:30:00Z","id":"test-id"},"dir":null}"#,
    "null"
)]
fn unsupported_direction_values_keep_their_own_error_category(
    #[case] cursor_json: &str,
    #[case] expected_direction: &str,
) {
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(cursor_json);

    let result = Cursor::<FixtureKey>::decode(&token);

    assert!(
        matches!(
            result,
            Err(CursorError::UnsupportedDirection { direction })
                if direction == expected_direction
        ),
        "direction {expected_direction} should be rejected as unsupported"
    );
}

#[test]
fn cursor_size_limit_is_inclusive_for_inputs_and_encoded_outputs() {
    for (key_len, expected_token_len) in [(6120, 8191), (6121, 8192)] {
        let cursor = Cursor::new("x".repeat(key_len));
        let token = cursor
            .encode()
            .expect("cursor at the accepted token boundary should encode");
        assert_eq!(
            token.len(),
            expected_token_len,
            "key length should create the requested token boundary"
        );
        assert_eq!(
            Cursor::<String>::decode(&token),
            Ok(cursor),
            "encoded tokens at or below 8192 bytes should decode"
        );
    }

    let oversized_output = Cursor::new("x".repeat(6122));
    assert_eq!(
        oversized_output.encode(),
        Err(CursorError::TokenTooLong {
            max_len: MAX_CURSOR_TOKEN_LEN,
        }),
        "an encoded token beyond the limit should fail before returning"
    );
}
