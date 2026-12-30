//! Shared version 2a Actix components and HTTP primitives.
//!
//! This crate hosts reusable transport-facing building blocks extracted from
//! application code so Wildside, Corbusier, and other services can share one
//! stable set of contracts.
//!
//! # Adapter availability
//!
//! Existing consumers can import both adapter families with default features.
#![cfg_attr(all(feature = "actix", feature = "openapi"), doc = r#"
```rust
use actix_v2a::{ErrorSchema, PageParams, extract_idempotency_key};
```
"#)]
#![cfg_attr(not(feature = "actix"), doc = r#"
Without the Actix adapter, its extractor is absent from the public API.

```compile_fail,E0432
use actix_v2a::extract_idempotency_key;
```
"#)]
#![cfg_attr(not(feature = "openapi"), doc = r#"
Without the OpenAPI adapter, schema types are absent from the public API.

```compile_fail,E0432
use actix_v2a::ErrorSchema;
```
"#)]

pub mod error;
#[cfg(feature = "actix")]
pub mod http;
pub mod idempotency;
pub mod listen;
#[cfg(feature = "openapi")]
pub mod openapi;
pub mod pagination;
pub mod sse;

pub use error::{Error, ErrorCode, ErrorValidationError, TRACE_ID_HEADER};
pub use idempotency::{
    IdempotencyKey,
    IdempotencyKeyValidationError,
    IdempotencyLookupQuery,
    IdempotencyLookupResult,
    IdempotencyRecord,
    MutationType,
    MutationTypeValidationError,
    PayloadHash,
    PayloadHashError,
    ReplayMetadata,
    ResponseSnapshot,
    canonicalize_and_hash,
};
pub use listen::{
    DEFAULT_LISTEN_PORT,
    ListenAddressError,
    parse_listen_ip,
    resolve_listen_address,
};
#[cfg(feature = "openapi")]
pub use openapi::{ErrorCodeSchema, ErrorSchema, ReplayMetadataSchema};
pub use pagination::{
    Cursor,
    CursorError,
    DEFAULT_LIMIT,
    Direction,
    MAX_LIMIT,
    PageParams,
    PageParamsError,
    Paginated,
    PaginationLinks,
};
pub use sse::{
    CACHE_CONTROL_HEADER,
    DEFAULT_HEARTBEAT_INTERVAL,
    EVENT_STREAM_CACHE_CONTROL,
    EventId,
    EventIdValidationError,
    HeartbeatPolicy,
    HeartbeatPolicyError,
    LAST_EVENT_ID_HEADER,
    ReplayCursor,
    ReplayCursorError,
    STREAM_RESET_EVENT_NAME,
    STREAM_RESET_REPLAY_UNAVAILABLE_PAYLOAD,
    SseFrameError,
    SseHeader,
    apply_event_stream_cache_control,
    extract_replay_cursor,
    map_replay_cursor_error,
    render_comment_frame,
    render_event_frame,
    render_heartbeat_frame,
    render_stream_reset_frame,
};

#[cfg(feature = "actix")]
pub use sse::{apply_actix_event_stream_cache_control, extract_actix_replay_cursor};

#[cfg(feature = "actix")]
pub use idempotency::{IDEMPOTENCY_CONFLICT_MESSAGE, IDEMPOTENCY_KEY_HEADER, extract_idempotency_key, map_idempotency_key_error};
