//! Downstream-style checks for the opt-in SSE compatibility corpus.

#![cfg(feature = "test-support")]

use actix_v2a::{
    EVENT_STREAM_CACHE_CONTROL,
    EventId,
    EventIdValidationError,
    ReplayCursorError,
    SseHeader,
    apply_event_stream_cache_control,
    extract_replay_cursor,
    map_replay_cursor_error,
    render_comment_frame,
    render_event_frame,
    render_heartbeat_frame,
    render_stream_reset_frame,
    sse::test_support::v1::{
        COMMENT_FRAME_CASES,
        CORPUS_VERSION,
        EVENT_FRAME_CASES,
        EVENT_ID_CASES,
        EVENT_STREAM_CACHE_CONTROL as EXPECTED_CACHE_CONTROL,
        EventIdExpectation,
        FrameExpectation,
        HEARTBEAT_FRAME,
        REPLAY_CURSOR_CASES,
        ReplayCursorExpectation,
        STREAM_RESET_FRAME,
    },
};

#[test]
fn consumer_corpus_version_and_constants_are_stable() {
    assert_eq!(
        CORPUS_VERSION, 1,
        "the first SSE fixture corpus must identify itself as version one"
    );
    assert_eq!(
        EXPECTED_CACHE_CONTROL, EVENT_STREAM_CACHE_CONTROL,
        "the corpus cache policy must match the public response policy"
    );
    assert_eq!(
        render_heartbeat_frame().expect("heartbeat frame should render"),
        HEARTBEAT_FRAME,
        "the heartbeat helper must match its shared wire fixture"
    );
    assert_eq!(
        render_stream_reset_frame().expect("stream reset frame should render"),
        STREAM_RESET_FRAME,
        "the replay reset helper must match its shared wire fixture"
    );
}

#[test]
fn consumer_corpus_covers_event_identifier_validation() {
    for case in EVENT_ID_CASES {
        match case.expected {
            EventIdExpectation::Valid => {
                let id =
                    EventId::new(case.input).expect("a valid corpus identifier should be accepted");
                assert_eq!(
                    id.as_str(),
                    case.input,
                    "{} should retain its original text",
                    case.name
                );
            }
            EventIdExpectation::Empty => assert_eq!(
                EventId::new(case.input),
                Err(EventIdValidationError::Empty),
                "{} should be rejected as empty",
                case.name
            ),
            EventIdExpectation::ForbiddenCharacter => assert_eq!(
                EventId::new(case.input),
                Err(EventIdValidationError::ForbiddenCharacter),
                "{} should be rejected for its wire-breaking byte",
                case.name
            ),
            other => panic!("unexpected v1 event identifier expectation {other:?}"),
        }
    }
}

#[test]
fn consumer_corpus_covers_event_frames() {
    for case in EVENT_FRAME_CASES {
        let event_id = case
            .event_id
            .map(EventId::new)
            .transpose()
            .expect("event-frame corpus identifiers should be valid");
        let actual = render_event_frame(event_id.as_ref(), case.event_name, case.data);
        assert_frame_result(actual, case.expected, case.name);
    }
}

#[test]
fn consumer_corpus_covers_comment_frames() {
    for case in COMMENT_FRAME_CASES {
        let actual = render_comment_frame(case.comment);
        assert_frame_result(actual, case.expected, case.name);
    }
}

#[test]
fn consumer_corpus_covers_replay_cursor_inputs() {
    for case in REPLAY_CURSOR_CASES {
        let headers: Vec<_> = case
            .values
            .iter()
            .map(|value| SseHeader::new("Last-Event-ID", *value))
            .collect();
        let actual = extract_replay_cursor(&headers);
        match case.expected {
            ReplayCursorExpectation::Missing => assert_eq!(
                actual.expect("missing and empty cursor cases should parse"),
                None,
                "{} should produce no replay cursor",
                case.name
            ),
            ReplayCursorExpectation::EventId(expected) => assert_eq!(
                actual
                    .expect("valid cursor case should parse")
                    .expect("valid cursor case should provide a value")
                    .as_ref(),
                expected,
                "{} should preserve the replay identifier",
                case.name
            ),
            ReplayCursorExpectation::InvalidHeader => assert_eq!(
                actual,
                Err(ReplayCursorError::InvalidHeader),
                "{} should reject duplicate header values",
                case.name
            ),
            ReplayCursorExpectation::ForbiddenCharacter => assert_eq!(
                actual,
                Err(ReplayCursorError::ForbiddenCharacter),
                "{} should reject its line break",
                case.name
            ),
            other => panic!("unexpected v1 replay cursor expectation {other:?}"),
        }
    }
}

#[test]
fn consumer_corpus_covers_cache_policy_and_error_mapping() {
    let mut headers = vec![SseHeader::new("Content-Type", "text/event-stream")];
    apply_event_stream_cache_control(&mut headers);
    assert!(
        headers.iter().any(|header| {
            header.name().eq_ignore_ascii_case("Cache-Control")
                && header.value() == EVENT_STREAM_CACHE_CONTROL
        }),
        "the public cache helper should install the fixture policy"
    );
    assert!(
        headers.iter().any(|header| {
            header.name().eq_ignore_ascii_case("Content-Type")
                && header.value() == "text/event-stream"
        }),
        "the public cache helper should preserve unrelated headers"
    );

    assert_eq!(
        map_replay_cursor_error(&ReplayCursorError::InvalidHeader).message(),
        "last-event-id header is malformed",
        "the malformed-header mapping should remain stable for consumers"
    );
}

fn assert_frame_result(
    actual: Result<String, actix_v2a::SseFrameError>,
    expected: FrameExpectation,
    case_name: &str,
) {
    match expected {
        FrameExpectation::Rendered(expected) => assert_eq!(
            actual.expect("valid frame corpus case should render"),
            expected,
            "{} should match the exact wire frame",
            case_name
        ),
        FrameExpectation::EmptyEventName => assert_eq!(
            actual,
            Err(actix_v2a::SseFrameError::EmptyEventName),
            "{} should reject an empty event name",
            case_name
        ),
        FrameExpectation::InvalidEventName => assert_eq!(
            actual,
            Err(actix_v2a::SseFrameError::InvalidEventName),
            "{} should reject a line break in the event name",
            case_name
        ),
        FrameExpectation::InvalidData => assert_eq!(
            actual,
            Err(actix_v2a::SseFrameError::InvalidData),
            "{} should reject NULL in event data",
            case_name
        ),
        FrameExpectation::InvalidComment => assert_eq!(
            actual,
            Err(actix_v2a::SseFrameError::InvalidComment),
            "{} should reject NULL in comment data",
            case_name
        ),
        other => panic!("unexpected v1 frame expectation {other:?}"),
    }
}

#[cfg(feature = "actix")]
#[test]
fn actix_consumer_can_apply_cache_and_extract_every_representable_cursor_case() {
    use actix_v2a::{apply_actix_event_stream_cache_control, extract_actix_replay_cursor};
    use actix_web::http::header::{CACHE_CONTROL, HeaderMap, HeaderName, HeaderValue};

    for case in REPLAY_CURSOR_CASES {
        if case.values.iter().any(|value| {
            value
                .chars()
                .any(|character| matches!(character, '\r' | '\n' | '\0'))
        }) {
            continue;
        }

        let mut headers = HeaderMap::new();
        let name = HeaderName::from_static("last-event-id");
        for value in case.values {
            headers.append(
                name.clone(),
                HeaderValue::from_str(value)
                    .expect("representable corpus header should be accepted by Actix"),
            );
        }
        let actual = extract_actix_replay_cursor(&headers);
        match case.expected {
            ReplayCursorExpectation::Missing => assert_eq!(
                actual.expect("missing and empty Actix cursor cases should parse"),
                None,
                "{} should produce no Actix replay cursor",
                case.name
            ),
            ReplayCursorExpectation::EventId(expected) => assert_eq!(
                actual
                    .expect("valid Actix cursor case should parse")
                    .expect("valid Actix cursor case should provide a value")
                    .as_ref(),
                expected,
                "{} should preserve the Actix replay identifier",
                case.name
            ),
            ReplayCursorExpectation::InvalidHeader => assert_eq!(
                actual,
                Err(ReplayCursorError::InvalidHeader),
                "{} should reject duplicate Actix values",
                case.name
            ),
            ReplayCursorExpectation::ForbiddenCharacter => assert_eq!(
                actual,
                Err(ReplayCursorError::ForbiddenCharacter),
                "{} is outside the values representable by HeaderValue",
                case.name
            ),
            other => panic!("unexpected v1 replay cursor expectation {other:?}"),
        }
    }

    let mut response_headers = HeaderMap::new();
    response_headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=60"),
    );
    apply_actix_event_stream_cache_control(&mut response_headers);
    assert_eq!(
        response_headers
            .get(CACHE_CONTROL)
            .expect("Actix response cache policy should be present"),
        EVENT_STREAM_CACHE_CONTROL,
        "the Actix adapter should replace stale cache policy"
    );
}
