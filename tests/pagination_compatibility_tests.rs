//! Verify the versioned pagination contract from an external consumer boundary.
#![cfg(feature = "test-support")]

use actix_v2a::pagination::{
    Cursor,
    CursorError,
    Direction,
    PageParams,
    PageParamsError,
    PaginationLinks,
    test_support::{
        COMPATIBILITY_FIXTURE_VERSION,
        CursorFixtureOutcome,
        cursor_fixtures,
        page_limit_fixtures,
        pagination_link_fixtures,
    },
};
use base64::Engine as _;
use proptest::prelude::*;
use serde_json::{Value, json};
use url::{Url, form_urlencoded};

#[test]
fn cursor_fixtures_preserve_the_version_one_wire_contract() {
    assert_eq!(
        COMPATIBILITY_FIXTURE_VERSION, 1,
        "consumer fixtures must retain their documented version"
    );
    for fixture in cursor_fixtures() {
        let decoded = Cursor::<Value>::decode(fixture.token);
        match fixture.outcome {
            CursorFixtureOutcome::Decoded {
                key_json,
                direction,
            } => {
                let cursor = decoded.expect("valid compatibility cursor should decode");
                let expected_key: Value =
                    serde_json::from_str(key_json).expect("fixture key JSON should be valid");
                assert_eq!(
                    cursor.key(),
                    &expected_key,
                    "{} should preserve the legacy key payload",
                    fixture.name
                );
                assert_eq!(
                    cursor.direction(),
                    direction,
                    "{} should preserve its pagination direction",
                    fixture.name
                );
            }
            CursorFixtureOutcome::InvalidBase64 => assert!(
                matches!(decoded, Err(CursorError::InvalidBase64 { .. })),
                "{} should retain the invalid base64 category",
                fixture.name
            ),
            CursorFixtureOutcome::Deserialize => assert!(
                matches!(decoded, Err(CursorError::Deserialize { .. })),
                "{} should retain the malformed key category",
                fixture.name
            ),
            CursorFixtureOutcome::UnsupportedDirection { value } => assert!(
                matches!(
                    decoded,
                    Err(CursorError::UnsupportedDirection { direction }) if direction == value
                ),
                "{} should report its unsupported direction value",
                fixture.name
            ),
        }
    }
}

#[test]
fn page_limit_fixtures_cover_legacy_and_boundary_values() {
    for fixture in page_limit_fixtures() {
        let result = PageParams::new(None, fixture.requested).map(|params| params.limit());
        match fixture.expected {
            Some(expected) => assert_eq!(
                result,
                Ok(expected),
                "requested limit {:?} should normalize to {expected}",
                fixture.requested
            ),
            None => assert_eq!(
                result,
                Err(PageParamsError::InvalidLimit),
                "requested limit {:?} should be rejected",
                fixture.requested
            ),
        }
    }
}

#[test]
fn link_fixtures_preserve_unrelated_pairs_and_replace_page_pairs() {
    for fixture in pagination_link_fixtures() {
        let request_url = Url::parse(fixture.request_url).expect("fixture URL should parse");
        let params = PageParams::new(
            fixture.current_cursor.map(str::to_owned),
            fixture.requested_limit,
        )
        .expect("fixture page parameters should normalize");
        let links = PaginationLinks::from_request(
            &request_url,
            &params,
            fixture.next_cursor,
            fixture.prev_cursor,
        );
        assert_eq!(
            links.self_, fixture.self_link,
            "self link should follow fixture {}",
            fixture.request_url
        );
        assert_eq!(
            links.next.as_deref(),
            fixture.next_link,
            "next link should follow fixture {}",
            fixture.request_url
        );
        assert_eq!(
            links.prev.as_deref(),
            fixture.prev_link,
            "previous link should follow fixture {}",
            fixture.request_url
        );
    }
}

proptest! {
    #[test]
    fn cursor_encoding_matches_an_independent_json_shape(
        created_at in string_regex("[[:print:]]{0,80}").expect("created-at strategy should parse"),
        id in string_regex("[[:print:]]{0,40}").expect("id strategy should parse"),
        is_previous in any::<bool>(),
    ) {
        let direction = if is_previous { Direction::Prev } else { Direction::Next };
        let key = json!({"created_at": created_at, "id": id});
        let cursor = Cursor::with_direction(key.clone(), direction);
        let token = cursor.encode().expect("generated cursor should encode");
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&token)
            .expect("encoder output should be base64url");
        let encoded_value: Value = serde_json::from_slice(&bytes)
            .expect("encoder output should contain JSON");
        let expected_direction = if is_previous { "Prev" } else { "Next" };
        let expected_value = json!({"key": key, "dir": expected_direction});
        prop_assert_eq!(
            encoded_value,
            expected_value,
            "encoded JSON should preserve the public key and direction fields"
        );
        let decoded = Cursor::<Value>::decode(&token)
            .expect("encoder output should decode through the public entry point");
        prop_assert_eq!(decoded.key(), cursor.key(), "decoded key should round trip");
        prop_assert_eq!(decoded.direction(), direction, "decoded direction should round trip");

        let padded = base64::engine::general_purpose::URL_SAFE.encode(&bytes);
        let from_padded = Cursor::<Value>::decode(&padded)
            .expect("padded base64url should decode through the public entry point");
        prop_assert_eq!(
            from_padded,
            cursor,
            "padded and unpadded base64url should decode to the same cursor"
        );
    }

    #[test]
    fn legacy_cursor_without_direction_defaults_to_next(
        key in string_regex("[[:print:]]{0,80}").expect("legacy key strategy should parse"),
    ) {
        let key_value = json!({"value": key});
        let payload = serde_json::to_vec(&json!({"key": key_value}))
            .expect("legacy cursor payload should serialize");
        let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload);
        let decoded = Cursor::<Value>::decode(&token)
            .expect("legacy cursor without dir should use the default direction");
        prop_assert_eq!(
            decoded.direction(),
            Direction::Next,
            "omitted direction should keep the legacy Next default"
        );
        prop_assert_eq!(
            decoded.key(),
            &key_value,
            "legacy key payload should be retained"
        );
    }

    #[test]
    fn page_limit_normalization_matches_an_independent_policy(
        requested in any::<Option<usize>>(),
    ) {
        let expected = match requested {
            None => Ok(20),
            Some(0) => Err(PageParamsError::InvalidLimit),
            Some(value) => Ok(value.min(100)),
        };
        let actual = PageParams::new(None, requested).map(|params| params.limit());
        prop_assert_eq!(
            actual,
            expected,
            "page limits should default, reject zero, and clamp to 100"
        );
    }

    #[test]
    fn link_builder_matches_an_independent_query_pair_oracle(
        request_pairs in prop::collection::vec(
            (
                string_regex("[a-z]{1,6}").expect("query-key strategy should parse"),
                string_regex("[[:print:]]{0,12}").expect("query-value strategy should parse"),
            ),
            0..8,
        ),
        current_cursor in prop::option::of(
            string_regex("[[:print:]]{0,24}").expect("cursor strategy should parse")
        ),
        next_cursor in prop::option::of(
            string_regex("[[:print:]]{0,24}").expect("next cursor strategy should parse")
        ),
        previous_cursor in prop::option::of(
            string_regex("[[:print:]]{0,24}").expect("previous cursor strategy should parse")
        ),
        requested_limit in 1usize..=150,
    ) {
        let mut query = form_urlencoded::Serializer::new(String::new());
        for (key, value) in request_pairs {
            query.append_pair(&key, &value);
        }
        let mut request_url = Url::parse("https://example.test/api/v1/items")
            .expect("base URL should parse");
        request_url.set_query(Some(&query.finish()));
        let params = PageParams::new(current_cursor.clone(), Some(requested_limit))
            .expect("positive generated limit should normalize");
        let links = PaginationLinks::from_request(
            &request_url,
            &params,
            next_cursor.as_deref(),
            previous_cursor.as_deref(),
        );

        let mut expected_self_pairs: Vec<(String, String)> = request_url
            .query_pairs()
            .filter(|(key, _)| key != "cursor" && key != "limit")
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        expected_self_pairs.push(("limit".to_owned(), params.limit().to_string()));
        if let Some(cursor) = &current_cursor {
            expected_self_pairs.push(("cursor".to_owned(), cursor.clone()));
        }
        let actual_self_pairs = query_pairs(&links.self_);
        prop_assert_eq!(
            actual_self_pairs,
            expected_self_pairs,
            "self links should preserve unrelated pairs and contain one limit and cursor"
        );

        let reapplied = PaginationLinks::from_request(
            &Url::parse(&links.self_).expect("generated self link should parse"),
            &params,
            next_cursor.as_deref(),
            previous_cursor.as_deref(),
        );
        prop_assert_eq!(
            reapplied.self_,
            links.self_,
            "reapplying links should not accumulate pagination query pairs"
        );

        for (link, cursor) in [
            (links.next.as_deref(), next_cursor.as_deref()),
            (links.prev.as_deref(), previous_cursor.as_deref()),
        ] {
            prop_assert_eq!(
                link.is_some(),
                cursor.is_some(),
                "optional link presence should follow its cursor"
            );
            if let (Some(link), Some(cursor)) = (link, cursor) {
                let mut expected_pairs = query_pairs(&links.self_)
                    .into_iter()
                    .filter(|(key, _)| key != "cursor")
                    .collect::<Vec<_>>();
                expected_pairs.push(("cursor".to_owned(), cursor.to_owned()));
                prop_assert_eq!(
                    query_pairs(link),
                    expected_pairs,
                    "directional links should replace only the cursor pair"
                );
            }
        }
    }
}

fn query_pairs(url: &str) -> Vec<(String, String)> {
    Url::parse(url)
        .expect("generated link should parse")
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect()
}
