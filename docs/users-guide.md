# User's Guide

This guide provides usage documentation for the `actix-v2a` crate's public API.
It assumes familiarity with Rust, Actix Web, and HTTP fundamentals.

## Selecting dependencies

Default builds retain the Actix Web integrations and OpenAPI schemas. A
domain crate or background worker can use the same public pagination, error,
idempotency and event types with `default-features = false` on its
`actix_v2a` dependency. Add `features = ["actix"]` for header extraction,
response conversion and event stream adapters, or `features = ["openapi"]`
for the schema types. Use both defaults for the HTTP examples below.

Cargo combines features requested by callers of the same version. A worker
that must remain framework-free needs a separate build from a service that
enables the adapters. Services select their own session and cookie features.

## Cursor pagination helpers

The `pagination` module provides shared cursor, query parameter, response
envelope, and link-building primitives for keyset pagination. Keyset pagination
means that each page uses an opaque cursor containing an ordered boundary key
rather than a numeric offset.

### Query parameters (`PageParams`)

Use `PageParams` with Actix Web's query extractor to parse the shared `cursor`
and `limit` query parameters:

<!-- tested-example: guide-pagination-query-params -->
```rust
use actix_v2a::pagination::{PageParams, Paginated, PaginationLinks};
use actix_web::{HttpRequest, get, web};
use url::Url;

#[get("/users")]
async fn list_users(
    req: HttpRequest,
    params: web::Query<PageParams>,
) -> Result<web::Json<Paginated<String>>, actix_v2a::Error> {
    let params = params.into_inner();
    let connection = req.connection_info();
    let path_and_query = req
        .uri()
        .path_and_query()
        .map_or("/", |value| value.as_str());
    let absolute_url = format!(
        "{}://{}{}",
        connection.scheme(),
        connection.host(),
        path_and_query
    );
    let request_url = Url::parse(&absolute_url)
        .map_err(|_| actix_v2a::Error::invalid_request_static("invalid request URI"))?;

    // Application code applies the cursor predicates and stable ordering.
    let users = vec!["Ada Lovelace".to_owned()];
    let next_cursor = None;
    let prev_cursor = None;

    Ok(web::Json(Paginated::new(
        users,
        params.limit(),
        PaginationLinks::from_request(&request_url, &params, next_cursor, prev_cursor),
    )))
}
```

`PageParams` normalizes page sizes consistently:

- Missing `limit`: uses `DEFAULT_LIMIT` (`20`).
- `limit` greater than `MAX_LIMIT`: clamps to `MAX_LIMIT` (`100`).
- `limit=0`: fails with `PageParamsError::InvalidLimit`.

### Cursor keys (`Cursor`)

Cursor keys must match the endpoint's stable ordering. A typical key contains a
sortable field followed by a unique tie-breaker:

<!-- tested-example: guide-cursor-key -->
```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct UserCursorKey {
    created_at: String,
    id: String,
}
```

The backing query must use the same fields in the same order for every page. If
the ordering changes between requests, clients may see skipped or duplicated
records. `actix-v2a` validates cursor encoding and decoding, but it cannot
prove that a downstream database index or query predicate is correct. Consumers
should cover those ordering invariants in their own repository or integration
tests.

Cursor tokens use base64url JSON. New tokens are emitted without padding, and
both padded and unpadded input are accepted. A cursor without a `dir` field
defaults to `Next`. Explicit `null` or an unsupported direction is reported as
`CursorError::UnsupportedDirection`. Encoded and decoded tokens are limited to
8 KiB. If a server key would produce a larger token, `Cursor::encode` returns
`CursorError::TokenTooLong`; consumer code should treat that as an internal
failure. Tokens received from clients that exceed the limit are invalid
requests.

### Consumer compatibility fixtures

Enable the `test-support` feature in a consumer's development dependency to
reuse the versioned pagination corpus:

Set `features = ["test-support"]` on the existing `actix-v2a` development
dependency. Consumers that do not use the adapter modules can also disable the
default features.

`pagination::test_support` exposes cursor, page-limit, and link fixtures under
`COMPATIBILITY_FIXTURE_VERSION`. Use them to check a downstream adapter against
the same legacy token inputs, error categories, limit boundaries, query-pair
preservation, and link replacement rules. Keep endpoint-specific cursor keys,
database ordering, and persistence checks in the consumer.

### Pagination error mapping

HTTP adapters should map caller-controlled pagination failures to
`ErrorCode::InvalidRequest`:

- `CursorError::InvalidBase64`
- `CursorError::Deserialize`
- `CursorError::UnsupportedDirection`
- `CursorError::TokenTooLong`
- `PageParamsError::InvalidLimit`

`CursorError::Serialize` indicates that the server could not encode its own
cursor key type. Map that failure to `ErrorCode::InternalError` and log the
underlying serialization error for investigation.
An oversized server-generated cursor also maps to `InternalError`, while an
oversized cursor supplied by the client maps to `InvalidRequest`.

### OpenAPI notes

Pagination query parameters are endpoint-local API details. Document them on
each endpoint rather than exposing a shared schema wrapper:

<!-- tested-example: guide-openapi-params -->
```rust
#[utoipa::path(
    get,
    path = "/users",
    params(
        ("cursor" = Option<String>, Query, description = "Opaque pagination cursor"),
        ("limit" = Option<usize>, Query, description = "Page size, capped at 100")
    )
)]
async fn list_users() {}
```

Endpoint response schemata should describe the concrete item type carried in
`Paginated<T>` because each endpoint owns its item schema and cursor key shape.

## API changes

### `Cursor::decode` parameter rename

The `value` parameter of `Cursor::decode` has been renamed to `token` to better
reflect its role as an opaque cursor token. Call sites are unaffected; no
source changes are required.

### Cursor direction diagnostics and token size

`CursorError::UnsupportedDirection` distinguishes an explicit `null`, unknown
string, or non-string direction from a cursor whose key shape cannot be decoded.
Code that exhaustively matches `CursorError` must add this variant.
`Cursor::encode` now rejects a generated token over 8 KiB. Earlier versions
could emit a token that `Cursor::decode` would reject, so callers should handle
`CursorError::TokenTooLong` from both entry points.

## Server-Sent Events (SSE) helpers

The `sse` module provides wire-level helpers for implementing Server-Sent
Events endpoints without imposing opinions on event store design or identifier
generation strategies.

### Event identifiers (`EventId`)

The `EventId` type wraps a validated string that is safe to emit in an SSE
`id:` line. Construction rejects three characters that would corrupt the SSE
wire format per the Web Hypertext Application Technology Working Group (WHATWG)
HTML specification § 9.2.6:

- Carriage return (U+000D)
- Line feed (U+000A)
- NULL (U+0000)

All other characters, including non-ASCII Unicode and whitespace, are accepted.
The identifier is treated as an opaque string with no trimming or format
requirements (UUID, integer, composite key, etc.).

#### Usage

<!-- tested-example: guide-event-id -->
```rust
use actix_v2a::EventId;

// Construct a validated identifier
let id = EventId::new("evt-001")?;

// Access the identifier string
assert_eq!(id.as_str(), "evt-001");

// Convert to String if needed
let id_string: String = id.into();
```

#### Error handling

Construction returns `EventIdValidationError`:

- `Empty` — the identifier value was empty.
- `ForbiddenCharacter` — the identifier contained CR, LF, or NULL.

### Replay cursors (`ReplayCursor`)

The `ReplayCursor` type wraps a validated `EventId` to distinguish between "an
identifier to attach to an outgoing SSE frame" and "an identifier received from
a client's reconnection header". The inner `EventId` carries the same
validation guarantees.

#### Extracting the `Last-Event-ID` header

Use `extract_actix_replay_cursor` to parse and validate the `Last-Event-ID`
request header in Actix Web handlers. The `extract_replay_cursor` function is
the framework-agnostic domain function and takes `&[SseHeader]`.

<!-- tested-example: guide-extract-actix-replay-cursor -->
```rust
use actix_v2a::{extract_actix_replay_cursor, map_replay_cursor_error};
use actix_web::HttpRequest;

fn handle_sse_request(req: HttpRequest) -> Result<(), actix_v2a::Error> {
    let replay_cursor = extract_actix_replay_cursor(req.headers())
        .map_err(|error| map_replay_cursor_error(&error))?;

    if let Some(cursor) = replay_cursor {
        // Client is reconnecting; start replay from cursor.event_id()
        let last_id = cursor.event_id();
        // ... resume stream from last_id
    } else {
        // New connection; start from beginning or latest event
        // ...
    }

    Ok(())
}
```

#### Replay cursor error handling

`extract_replay_cursor` and `From<EventIdValidationError>` can both produce
`ReplayCursorError`, but they do not expose the same variants:

- `InvalidHeader` — the `Last-Event-ID` header was malformed because it was
  duplicated or, at the Actix adapter boundary, contained a non-UTF-8 value.
- `ReplayCursorError::Empty` — the event identifier value was empty. This
  variant exists for API completeness via `From<EventIdValidationError>` and is
  observable when converting `EventIdValidationError::Empty` into
  `ReplayCursorError`.
- `ForbiddenCharacter` — the event identifier contained CR, LF, or NULL. This
  variant can be returned by `extract_replay_cursor` or by converting
  `EventIdValidationError::ForbiddenCharacter`.

`extract_replay_cursor` never returns `ReplayCursorError::Empty`. An empty
`Last-Event-ID` header is treated as `Ok(None)` per the WHATWG specification's
reset semantics, so callers only see `ReplayCursorError::Empty` after an
explicit `From<EventIdValidationError>` conversion.

<!-- tested-example: guide-classify-replay-errors -->
```rust
use actix_v2a::{EventIdValidationError, ReplayCursorError, SseHeader, extract_replay_cursor};

fn classify(headers: &[SseHeader]) -> Result<&'static str, ReplayCursorError> {
    match extract_replay_cursor(headers) {
        Ok(Some(_)) => Ok("resume"),
        Ok(None) => Ok("start"),
        Err(ReplayCursorError::InvalidHeader) => Ok("reject malformed header"),
        Err(ReplayCursorError::ForbiddenCharacter) => Ok("reject unsafe identifier"),
        Err(ReplayCursorError::Empty) => unreachable!(
            "extract_replay_cursor returns Ok(None) for empty Last-Event-ID headers"
        ),
    }
}

fn classify_converted(error: EventIdValidationError) -> &'static str {
    match ReplayCursorError::from(error) {
        ReplayCursorError::Empty => "reject empty converted identifier",
        ReplayCursorError::ForbiddenCharacter => "reject unsafe identifier",
        ReplayCursorError::InvalidHeader => unreachable!(
            "From<EventIdValidationError> never produces InvalidHeader"
        ),
    }
}
```

#### Operator observability

`extract_actix_replay_cursor` emits a `tracing::error!` event whenever header
extraction fails at the Actix adapter boundary. Operators can observe these
events with any `tracing` subscriber, such as `tracing-subscriber` with
`EnvFilter`.

Each error event carries two structured fields:

- `header_name` — always `"Last-Event-ID"`.
- `error_variant` — the name of the `ReplayCursorError` variant:
  `"InvalidHeader"`, `"Empty"`, or `"ForbiddenCharacter"`.

To capture these events, configure a subscriber that accepts ERROR-level events
from the crate:

<!-- tested-example: guide-operator-log-command -->
```sh
RUST_LOG=actix_v2a=error cargo run
```

Example event fields emitted for a duplicate `Last-Event-ID` header:

<!-- tested-example: guide-operator-log-output -->
```plaintext
ERROR actix_v2a::sse::replay_cursor: replay cursor header extraction failed
  header_name="Last-Event-ID"
  error_variant="InvalidHeader"
```

The message text differs by call site:

- `"replay cursor header extraction failed"` — duplicate or
  forbidden-character header values.
- `"replay cursor header is invalid UTF-8"` — non-UTF-8 bytes in the Actix
  header value.

The framework-agnostic `extract_replay_cursor` function remains a pure query
and returns typed errors without emitting tracing events itself.

#### Header extraction behaviour

- Missing `Last-Event-ID` header: `Ok(None)`
- Empty `Last-Event-ID` value: `Ok(None)` (consistent with WHATWG specification
  treatment of empty `id:` fields as a reset)
- Valid non-empty value: `Ok(Some(ReplayCursor))`
- Duplicate headers: `Err(ReplayCursorError::InvalidHeader)`
- Non-UTF-8 value: `Err(ReplayCursorError::InvalidHeader)`
- Forbidden characters (CR, LF, NULL):
  `Err(ReplayCursorError::ForbiddenCharacter)`

#### Error mapping

Use `map_replay_cursor_error` to convert validation failures to the shared API
error envelope:

<!-- tested-example: guide-map-replay-cursor-error -->
```rust
use actix_v2a::{extract_actix_replay_cursor, map_replay_cursor_error};
use actix_web::HttpRequest;

fn handle_sse_request(req: HttpRequest) -> Result<(), actix_v2a::Error> {
    let replay_cursor = extract_actix_replay_cursor(req.headers())
        .map_err(|e| map_replay_cursor_error(&e))?;

    // ... use replay_cursor
    Ok(())
}
```

All validation errors map to `ErrorCode::InvalidRequest` with descriptive
messages suitable for client responses.

### Header constant

The `LAST_EVENT_ID_HEADER` constant provides the standardized header name:

<!-- tested-example: guide-last-event-id-header -->
```rust
use actix_v2a::{LAST_EVENT_ID_HEADER, SseHeader, extract_replay_cursor};

let headers = vec![SseHeader::new(LAST_EVENT_ID_HEADER, "evt-001")];
let cursor = extract_replay_cursor(&headers)
    .expect("valid header")
    .expect("cursor present");
assert_eq!(cursor.as_ref(), "evt-001");
```

### Frame rendering

Use `render_event_frame` to emit complete SSE event frames terminated by a
blank line:

<!-- tested-example: guide-render-event-frame -->
```rust
use actix_v2a::{EventId, render_event_frame};

let id = EventId::new("evt-001")?;
let frame = render_event_frame(
    Some(&id),
    Some("message_created"),
    "first line\nsecond line",
)?;

assert_eq!(
    frame,
    "id: evt-001\nevent: message_created\ndata: first line\ndata: second line\n\n"
);
```

Rendering rules:

- `event_id` and `event_name` are optional.
- Omitting `event_name` preserves the browser-default `message` event.
- `data` is always emitted and is split into one `data:` line per logical
  line.
- `\r`, `\n`, and `\r\n` are normalized as logical line breaks.
- `Some("")` for `event_name` is rejected with `SseFrameError::EmptyEventName`.
- Event names containing CR, LF, or NULL are rejected with
  `SseFrameError::InvalidEventName`.
- NULL is rejected in `data` with `SseFrameError::InvalidData`.

Use `render_comment_frame` for heartbeat traffic or other comment frames:

<!-- tested-example: guide-render-comment-frame -->
```rust
use actix_v2a::render_comment_frame;

let heartbeat = render_comment_frame("")?;
assert_eq!(heartbeat, ":\n\n");
```

Comment rendering also normalizes `\r`, `\n`, and `\r\n` into logical line
breaks and rejects NULL with `SseFrameError::InvalidComment`.

### Shared heartbeat helper

Use `HeartbeatPolicy` when an endpoint needs the shared heartbeat cadence in
typed form:

<!-- tested-example: guide-heartbeat-policy -->
```rust
use std::time::Duration;
use actix_v2a::{DEFAULT_HEARTBEAT_INTERVAL, HeartbeatPolicy};

let default_policy = HeartbeatPolicy::default();
assert_eq!(default_policy.interval(), DEFAULT_HEARTBEAT_INTERVAL);

let custom_policy = HeartbeatPolicy::new(Duration::from_secs(5))?;
assert_eq!(custom_policy.interval(), Duration::from_secs(5));
```

The default interval is 20 seconds. `HeartbeatPolicy::new` rejects
`Duration::ZERO`, so applications must make an explicit choice if they want to
disable heartbeat scheduling entirely.

Use `render_heartbeat_frame` to emit the canonical heartbeat wire frame:

<!-- tested-example: guide-render-heartbeat-frame -->
```rust
use actix_v2a::render_heartbeat_frame;

let frame = render_heartbeat_frame()?;
assert_eq!(frame, ":\n\n");
```

This crate still does not schedule heartbeats. Applications remain responsible
for timer ownership, background tasks, and stream lifecycle.

### Shared `stream_reset` helper

Use `render_stream_reset_frame` when replay cannot resume from the supplied
cursor:

<!-- tested-example: guide-render-stream-reset-frame -->
```rust
use actix_v2a::{
    STREAM_RESET_EVENT_NAME,
    STREAM_RESET_REPLAY_UNAVAILABLE_PAYLOAD,
    render_stream_reset_frame,
};

let frame = render_stream_reset_frame()?;

assert_eq!(STREAM_RESET_EVENT_NAME, "stream_reset");
assert_eq!(
    STREAM_RESET_REPLAY_UNAVAILABLE_PAYLOAD,
    "{\"reason\":\"replay_unavailable\"}"
);
assert_eq!(
    frame,
    "event: stream_reset\ndata: {\"reason\":\"replay_unavailable\"}\n\n"
);
```

The helper is fixed to the shared control event and does not expose a generic
application-event builder.

### Live-stream cache headers

Use `apply_actix_event_stream_cache_control` to set the canonical anti-reuse
policy for a live event stream in Actix Web responses.

<!-- tested-example: guide-cache-control -->
```rust
use actix_v2a::{EVENT_STREAM_CACHE_CONTROL, CACHE_CONTROL_HEADER};
use actix_v2a::apply_actix_event_stream_cache_control;
use actix_web::http::header::HeaderMap;

let mut headers = HeaderMap::new();
apply_actix_event_stream_cache_control(&mut headers);

let value = headers
    .get(CACHE_CONTROL_HEADER)
    .expect("cache header should be present")
    .to_str()
    .expect("header should be valid UTF-8");
assert_eq!(value, EVENT_STREAM_CACHE_CONTROL);
```

The `apply_actix_event_stream_cache_control` function is the Actix-specific
adapter. The `apply_event_stream_cache_control` function is the
framework-agnostic domain function that takes `&mut Vec<SseHeader>`.

## Identifier generation strategies

The SSE helpers do not prescribe how identifiers are generated. Downstream
services may use:

- UUIDs for globally unique identifiers across distributed systems.
- Monotonic counters or sequence numbers for ordered event streams.
- Composite keys encoding timestamp, partition, or offset information.
- Any other scheme that produces string values free of CR, LF, and NULL.

The `EventId` type validates the wire safety of the identifier, not its format
or generation strategy.

## Integration notes

- The SSE helpers are transport-focused and independent of event store
  persistence models, routing logic, or authorization policies.
- Event identifiers are preserved verbatim (no trimming) to support opaque
  schemes where whitespace may be meaningful.
- Validation occurs at construction time; once an `EventId` is created, it is
  guaranteed wire-safe.
- This crate still does not provide a convenience Actix responder or stream
  lifecycle abstraction for SSE endpoints.
- The `Last-Event-ID` header extraction follows the same single-header-or-error
  pattern used by the `extract_idempotency_key` function in the idempotency
  module.
- The heartbeat helper surface is intentionally wire-only: this crate exposes
  interval data and rendered frames, not timer orchestration.

For implementation guidance and internal conventions, see
[`developers-guide.md`](developers-guide.md).
