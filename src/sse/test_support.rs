//! Opt-in consumer fixtures for the shared SSE wire contract.
//!
//! Enable the crate's `test-support` feature to use the versioned examples
//! from an integration test or a downstream consumer contract test.

/// Versioned, static examples for event frames, identifiers, and replay
/// cursors.
pub mod v1 {
    /// Version number for the first shared SSE compatibility corpus.
    pub const CORPUS_VERSION: u16 = 1;

    /// Expected result category for one event identifier example.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    #[non_exhaustive]
    pub enum EventIdExpectation {
        /// The identifier should be accepted without changing its text.
        Valid,
        /// The empty identifier should be rejected.
        Empty,
        /// An identifier containing CR, LF, or NULL should be rejected.
        ForbiddenCharacter,
    }

    /// Event identifier input and its expected validation category.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct EventIdCase {
        /// Short description for test output.
        pub name: &'static str,
        /// Identifier text passed to the public constructor.
        pub input: &'static str,
        /// Expected validation category.
        pub expected: EventIdExpectation,
    }

    /// Valid and invalid identifier examples shared with downstream tests.
    pub const EVENT_ID_CASES: &[EventIdCase] = &[
        EventIdCase {
            name: "ASCII identifier",
            input: "evt-001",
            expected: EventIdExpectation::Valid,
        },
        EventIdCase {
            name: "UTF-8 identifier",
            input: "événement-🎉",
            expected: EventIdExpectation::Valid,
        },
        EventIdCase {
            name: "empty identifier",
            input: "",
            expected: EventIdExpectation::Empty,
        },
        EventIdCase {
            name: "carriage return",
            input: "evt\r001",
            expected: EventIdExpectation::ForbiddenCharacter,
        },
        EventIdCase {
            name: "line feed",
            input: "evt\n001",
            expected: EventIdExpectation::ForbiddenCharacter,
        },
        EventIdCase {
            name: "null byte",
            input: "evt\000001",
            expected: EventIdExpectation::ForbiddenCharacter,
        },
    ];

    /// Expected outcome category for a frame rendering example.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    #[non_exhaustive]
    pub enum FrameExpectation {
        /// The rendered wire frame must match the supplied string.
        Rendered(&'static str),
        /// An empty event name must be rejected.
        EmptyEventName,
        /// A line break or NULL in the event name must be rejected.
        InvalidEventName,
        /// NULL in event data must be rejected.
        InvalidData,
        /// NULL in a comment must be rejected.
        InvalidComment,
    }

    /// Inputs and expected result for an SSE event frame.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct EventFrameCase {
        /// Short description for test output.
        pub name: &'static str,
        /// Optional event identifier.
        pub event_id: Option<&'static str>,
        /// Optional event name.
        pub event_name: Option<&'static str>,
        /// Data as supplied to the renderer.
        pub data: &'static str,
        /// Expected exact wire frame or validation error.
        pub expected: FrameExpectation,
    }

    /// Event frame examples covering Unicode, blank lines, trailing breaks,
    /// and invalid field values.
    pub const EVENT_FRAME_CASES: &[EventFrameCase] = &[
        EventFrameCase {
            name: "single line with identifier and event name",
            event_id: Some("evt-001"),
            event_name: Some("message_created"),
            data: "hello",
            expected: FrameExpectation::Rendered(
                "id: evt-001\nevent: message_created\ndata: hello\n\n",
            ),
        },
        EventFrameCase {
            name: "CRLF, blank line, and trailing newline",
            event_id: None,
            event_name: None,
            data: "first\r\n\nlast\n",
            expected: FrameExpectation::Rendered("data: first\ndata:\ndata: last\ndata:\n\n"),
        },
        EventFrameCase {
            name: "UTF-8 data",
            event_id: Some("evt-002"),
            event_name: Some("更新"),
            data: "café 🎉",
            expected: FrameExpectation::Rendered("id: evt-002\nevent: 更新\ndata: café 🎉\n\n"),
        },
        EventFrameCase {
            name: "empty event name",
            event_id: None,
            event_name: Some(""),
            data: "hello",
            expected: FrameExpectation::EmptyEventName,
        },
        EventFrameCase {
            name: "event name containing a line feed",
            event_id: None,
            event_name: Some("bad\nname"),
            data: "hello",
            expected: FrameExpectation::InvalidEventName,
        },
        EventFrameCase {
            name: "data containing a null byte",
            event_id: None,
            event_name: None,
            data: "bad\0data",
            expected: FrameExpectation::InvalidData,
        },
    ];

    /// Inputs and expected result for one SSE comment frame.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct CommentFrameCase {
        /// Short description for test output.
        pub name: &'static str,
        /// Comment text as supplied to the renderer.
        pub comment: &'static str,
        /// Expected exact wire frame or validation error.
        pub expected: FrameExpectation,
    }

    /// Comment examples covering heartbeat, Unicode, line endings, and NULL.
    pub const COMMENT_FRAME_CASES: &[CommentFrameCase] = &[
        CommentFrameCase {
            name: "empty heartbeat comment",
            comment: "",
            expected: FrameExpectation::Rendered(":\n\n"),
        },
        CommentFrameCase {
            name: "UTF-8 comment with CRLF and trailing line break",
            comment: "更新\r\nlast\n",
            expected: FrameExpectation::Rendered(": 更新\n: last\n:\n\n"),
        },
        CommentFrameCase {
            name: "comment containing a null byte",
            comment: "bad\0comment",
            expected: FrameExpectation::InvalidComment,
        },
    ];

    /// Expected outcome category when extracting a replay cursor.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    #[non_exhaustive]
    pub enum ReplayCursorExpectation {
        /// No replay cursor is expected.
        Missing,
        /// The supplied identifier should be preserved exactly.
        EventId(&'static str),
        /// Duplicate or non-UTF-8 framework headers should be rejected.
        InvalidHeader,
        /// A non-empty header value containing CR, LF, or NULL is invalid.
        ForbiddenCharacter,
    }

    /// One set of `Last-Event-ID` values and its expected domain result.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct ReplayCursorCase {
        /// Short description for test output.
        pub name: &'static str,
        /// Header values in wire order. More than one value represents a
        /// duplicate `Last-Event-ID` field.
        pub values: &'static [&'static str],
        /// Expected replay-cursor result.
        pub expected: ReplayCursorExpectation,
    }

    /// Replay cursor examples for missing, empty, UTF-8, duplicate, and
    /// forbidden values.
    pub const REPLAY_CURSOR_CASES: &[ReplayCursorCase] = &[
        ReplayCursorCase {
            name: "missing header",
            values: &[],
            expected: ReplayCursorExpectation::Missing,
        },
        ReplayCursorCase {
            name: "empty header",
            values: &[""],
            expected: ReplayCursorExpectation::Missing,
        },
        ReplayCursorCase {
            name: "single identifier",
            values: &["evt-001"],
            expected: ReplayCursorExpectation::EventId("evt-001"),
        },
        ReplayCursorCase {
            name: "UTF-8 identifier",
            values: &["événement-🎉"],
            expected: ReplayCursorExpectation::EventId("événement-🎉"),
        },
        ReplayCursorCase {
            name: "duplicate header values",
            values: &["evt-001", "evt-002"],
            expected: ReplayCursorExpectation::InvalidHeader,
        },
        ReplayCursorCase {
            name: "forbidden domain value",
            values: &["evt\n001"],
            expected: ReplayCursorExpectation::ForbiddenCharacter,
        },
    ];

    /// Canonical frame emitted by the shared heartbeat helper.
    pub const HEARTBEAT_FRAME: &str = ":\n\n";

    /// Canonical `stream_reset` frame emitted when replay is unavailable.
    pub const STREAM_RESET_FRAME: &str =
        "event: stream_reset\ndata: {\"reason\":\"replay_unavailable\"}\n\n";

    /// Canonical cache policy for live event-stream responses.
    pub const EVENT_STREAM_CACHE_CONTROL: &str = "no-cache, no-store, must-revalidate";
}
