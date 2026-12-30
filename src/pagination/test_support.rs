//! Versioned pagination cases for consumer compatibility tests.
//!
//! Enable the crate's `test-support` feature to compare an application adapter
//! with these shared wire inputs and expected results.

use super::Direction;

/// Revision of the shared pagination fixture contract.
pub const COMPATIBILITY_FIXTURE_VERSION: u16 = 1;

/// Expected result for decoding one shared cursor fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorFixtureOutcome {
    /// A valid cursor with this key payload and direction.
    Decoded {
        /// JSON representation of the key.
        key_json: &'static str,
        /// Direction expected after decoding.
        direction: Direction,
    },
    /// The token is not valid base64url.
    InvalidBase64,
    /// The decoded JSON does not contain a compatible key.
    Deserialize,
    /// The direction field is present but is not a supported direction.
    UnsupportedDirection {
        /// Stable rendering of the rejected value.
        value: &'static str,
    },
}

/// One base64url input and the expected shared decode result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorCompatibilityFixture {
    /// Stable name for the compatibility case.
    pub name: &'static str,
    /// Base64url encoded cursor JSON.
    pub token: &'static str,
    /// Expected decoded value or error category.
    pub outcome: CursorFixtureOutcome,
}

const CURSOR_FIXTURES: [CursorCompatibilityFixture; 8] = [
    CursorCompatibilityFixture {
        name: "legacy omitted direction",
        token: "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDMtMjJUMTA6MzA6MDBaIiwiaWQiOiI4YjExNmM1Ni0wYTU4LTRjNTUtYjdkNy0wNmVlNmJiZGRiOGMifX0",
        outcome: CursorFixtureOutcome::Decoded {
            key_json: r#"{"created_at":"2026-03-22T10:30:00Z","id":"8b116c56-0a58-4c55-b7d7-06ee6bbddb8c"}"#,
            direction: Direction::Next,
        },
    },
    CursorCompatibilityFixture {
        name: "explicit next direction",
        token: "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDMtMjJUMTA6MzA6MDBaIiwiaWQiOiI4YjExNmM1Ni0wYTU4LTRjNTUtYjdkNy0wNmVlNmJiZGRiOGMifSwiZGlyIjoiTmV4dCJ9",
        outcome: CursorFixtureOutcome::Decoded {
            key_json: r#"{"created_at":"2026-03-22T10:30:00Z","id":"8b116c56-0a58-4c55-b7d7-06ee6bbddb8c"}"#,
            direction: Direction::Next,
        },
    },
    CursorCompatibilityFixture {
        name: "explicit previous direction",
        token: "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDMtMjJUMTA6MzA6MDBaIiwiaWQiOiJ0ZXN0LWlkIn0sImRpciI6IlByZXYifQ==",
        outcome: CursorFixtureOutcome::Decoded {
            key_json: r#"{"created_at":"2026-03-22T10:30:00Z","id":"test-id"}"#,
            direction: Direction::Prev,
        },
    },
    CursorCompatibilityFixture {
        name: "unknown direction string",
        token: "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDMtMjJUMTA6MzA6MDBaIiwiaWQiOiI4YjExNmM1Ni0wYTU4LTRjNTUtYjdkNy0wNmVlNmJiZGRiOGMifSwiZGlyIjoiU2lkZXdheXMifQ==",
        outcome: CursorFixtureOutcome::UnsupportedDirection { value: "Sideways" },
    },
    CursorCompatibilityFixture {
        name: "numeric direction",
        token: "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDMtMjJUMTA6MzA6MDBaIiwiaWQiOiI4YjExNmM1Ni0wYTU4LTRjNTUtYjdkNy0wNmVlNmJiZGRiOGMifSwiZGlyIjoxMjN9",
        outcome: CursorFixtureOutcome::UnsupportedDirection { value: "123" },
    },
    CursorCompatibilityFixture {
        name: "null direction",
        token: "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDMtMjJUMTA6MzA6MDBaIiwiaWQiOiI4YjExNmM1Ni0wYTU4LTRjNTUtYjdkNy0wNmVlNmJiZGRiOGMifSwiZGlyIjpudWxsfQ==",
        outcome: CursorFixtureOutcome::UnsupportedDirection { value: "null" },
    },
    CursorCompatibilityFixture {
        name: "array direction",
        token: "eyJrZXkiOnsiY3JlYXRlZF9hdCI6IjIwMjYtMDMtMjJUMTA6MzA6MDBaIiwiaWQiOiI4YjExNmM1Ni0wYTU4LTRjNTUtYjdkNy0wNmVlNmJiZGRiOGMifSwiZGlyIjpbXX0=",
        outcome: CursorFixtureOutcome::UnsupportedDirection { value: "[]" },
    },
    CursorCompatibilityFixture {
        name: "missing key",
        token: "eyJ1bmV4cGVjdGVkIjp0cnVlfQ==",
        outcome: CursorFixtureOutcome::Deserialize,
    },
];

/// Return the version-one cursor compatibility cases.
///
/// # Examples
///
/// ```
/// use actix_v2a::pagination::test_support::cursor_fixtures;
///
/// assert_eq!(
///     cursor_fixtures().len(),
///     8,
///     "the version-one cursor corpus includes valid and rejected values"
/// );
/// ```
#[must_use]
pub const fn cursor_fixtures() -> &'static [CursorCompatibilityFixture; 8] { &CURSOR_FIXTURES }

/// One input limit and its normalized result, where `None` means rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageLimitFixture {
    /// Requested limit, with `None` representing an omitted query parameter.
    pub requested: Option<usize>,
    /// Expected normalized limit, or `None` when the request is invalid.
    pub expected: Option<usize>,
}

const PAGE_LIMIT_FIXTURES: [PageLimitFixture; 8] = [
    PageLimitFixture {
        requested: None,
        expected: Some(20),
    },
    PageLimitFixture {
        requested: Some(0),
        expected: None,
    },
    PageLimitFixture {
        requested: Some(1),
        expected: Some(1),
    },
    PageLimitFixture {
        requested: Some(19),
        expected: Some(19),
    },
    PageLimitFixture {
        requested: Some(20),
        expected: Some(20),
    },
    PageLimitFixture {
        requested: Some(100),
        expected: Some(100),
    },
    PageLimitFixture {
        requested: Some(101),
        expected: Some(100),
    },
    PageLimitFixture {
        requested: Some(usize::MAX),
        expected: Some(100),
    },
];

/// Return the version-one page limit compatibility cases.
#[must_use]
pub const fn page_limit_fixtures() -> &'static [PageLimitFixture; 8] { &PAGE_LIMIT_FIXTURES }

/// One request and the expected pagination links built from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaginationLinkFixture {
    /// Request URL including unrelated and pagination query pairs.
    pub request_url: &'static str,
    /// Current opaque cursor to place in the self link.
    pub current_cursor: Option<&'static str>,
    /// Requested page limit before normalization.
    pub requested_limit: Option<usize>,
    /// Optional cursor for the next page.
    pub next_cursor: Option<&'static str>,
    /// Optional cursor for the previous page.
    pub prev_cursor: Option<&'static str>,
    /// Expected self link.
    pub self_link: &'static str,
    /// Expected next link, if the page has one.
    pub next_link: Option<&'static str>,
    /// Expected previous link, if the page has one.
    pub prev_link: Option<&'static str>,
}

const PAGINATION_LINK_FIXTURES: [PaginationLinkFixture; 2] = [
    PaginationLinkFixture {
        request_url: "https://example.test/api/v1/users?role=admin&tag=one&tag=two&cursor=stale&limit=1&sort=name%2Bcreated_at",
        current_cursor: Some("current token"),
        requested_limit: Some(25),
        next_cursor: Some("next/token"),
        prev_cursor: Some("before?cursor"),
        self_link: "https://example.test/api/v1/users?role=admin&tag=one&tag=two&sort=name%2Bcreated_at&limit=25&cursor=current+token",
        next_link: Some("https://example.test/api/v1/users?role=admin&tag=one&tag=two&sort=name%2Bcreated_at&limit=25&cursor=next%2Ftoken"),
        prev_link: Some("https://example.test/api/v1/users?role=admin&tag=one&tag=two&sort=name%2Bcreated_at&limit=25&cursor=before%3Fcursor"),
    },
    PaginationLinkFixture {
        request_url: "https://example.test/api/v1/users?cursor=stale&limit=500&sort=created_at",
        current_cursor: None,
        requested_limit: None,
        next_cursor: None,
        prev_cursor: None,
        self_link: "https://example.test/api/v1/users?sort=created_at&limit=20",
        next_link: None,
        prev_link: None,
    },
];

/// Return the version-one pagination link compatibility cases.
#[must_use]
pub const fn pagination_link_fixtures() -> &'static [PaginationLinkFixture; 2] {
    &PAGINATION_LINK_FIXTURES
}
