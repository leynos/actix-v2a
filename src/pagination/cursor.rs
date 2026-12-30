//! Opaque cursor encoding and decoding helpers.
//!
//! A cursor is a base64url-encoded JSON representation of one ordering key and
//! a pagination direction. The token is URL-safe and opaque to clients, but it
//! is not signed or encrypted. Do not place secrets in cursor keys, and treat
//! decoded cursor data as caller-controlled input.

use base64::{
    Engine as _,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use thiserror::Error;
use tracing::{debug, instrument};

const MAX_CURSOR_TOKEN_LEN: usize = 8 * 1024;

/// Direction of pagination relative to the cursor.
///
/// Indicates whether the cursor represents a position for fetching
/// the next page (forward in sort order) or the previous page
/// (backward in sort order).
///
/// # Examples
///
/// ```
/// use actix_v2a::pagination::Direction;
///
/// let forward = Direction::Next;
/// let backward = Direction::Prev;
///
/// assert_ne!(forward, backward);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Forward in the sort order (for example, newer items if sorting ascending).
    #[default]
    Next,
    /// Backward in the sort order (for example, older items).
    Prev,
}

/// Cursor wrapper for an ordered boundary key with direction.
///
/// The encoded representation is base64url JSON and must be treated as opaque
/// by clients. The direction indicates whether this cursor is meant for
/// fetching the next page (forward) or previous page (backward).
///
/// # Example
///
/// ```
/// use actix_v2a::pagination::{Cursor, Direction};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// struct UserKey {
///     created_at: String,
///     id: String,
/// }
///
/// let cursor = Cursor::new(UserKey {
///     created_at: "2026-03-22T10:30:00Z".to_owned(),
///     id: "8b116c56-0a58-4c55-b7d7-06ee6bbddb8c".to_owned(),
/// });
/// let encoded = cursor.encode().expect("cursor encoding succeeds");
/// let decoded = Cursor::<UserKey>::decode(&encoded).expect("cursor decoding succeeds");
///
/// assert_eq!(decoded.key(), cursor.key());
/// assert_eq!(decoded.direction(), Direction::Next);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor<Key> {
    key: Key,
    #[serde(default)]
    dir: Direction,
}

#[derive(Debug, Deserialize)]
struct CursorWire<Key> {
    key: Key,
    #[serde(default, deserialize_with = "deserialize_wire_direction")]
    dir: WireDirection,
}

/// Distinguish an omitted direction from explicit `null` and other values.
#[derive(Debug, Default)]
enum WireDirection {
    #[default]
    Absent,
    Null,
    Present(serde_json::Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DirectionTag {
    Absent,
    Null,
    Next,
    Prev,
    Unsupported,
}

fn deserialize_wire_direction<'de, D>(deserializer: D) -> Result<WireDirection, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(if value.is_null() {
        WireDirection::Null
    } else {
        WireDirection::Present(value)
    })
}

/// Errors raised while encoding or decoding opaque cursors.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CursorError {
    /// The cursor key could not be serialized into JSON.
    #[error("cursor JSON serialization failed: {message}")]
    Serialize {
        /// Human-readable serialization failure details.
        message: String,
    },
    /// The encoded token was not valid base64url.
    #[error("cursor is not valid base64url: {message}")]
    InvalidBase64 {
        /// Human-readable base64 decoding failure details.
        message: String,
    },
    /// The encoded or decoded token exceeded the shared size limit.
    #[error("cursor token exceeds maximum length of {max_len} bytes")]
    TokenTooLong {
        /// The maximum permitted encoded-token length in bytes.
        max_len: usize,
    },
    /// The decoded JSON payload did not match the expected key shape.
    #[error("cursor JSON deserialization failed: {message}")]
    Deserialize {
        /// Human-readable deserialization failure details.
        message: String,
    },
    /// The decoded JSON payload used a direction this crate cannot navigate.
    #[error("cursor direction is unsupported: {direction}")]
    UnsupportedDirection {
        /// Direction value found in the cursor payload.
        direction: String,
    },
}

impl<Key> Cursor<Key> {
    /// Construct a cursor from one ordering key with the default direction (`Next`).
    ///
    /// # Examples
    ///
    /// ```
    /// use actix_v2a::pagination::{Cursor, Direction};
    ///
    /// let cursor = Cursor::new("my-key");
    /// assert_eq!(cursor.direction(), Direction::Next);
    /// ```
    #[must_use]
    pub const fn new(key: Key) -> Self {
        Self {
            key,
            dir: Direction::Next,
        }
    }

    /// Construct a cursor from one ordering key with an explicit direction.
    ///
    /// # Examples
    ///
    /// ```
    /// use actix_v2a::pagination::{Cursor, Direction};
    ///
    /// let cursor = Cursor::with_direction("my-key", Direction::Prev);
    /// assert_eq!(cursor.direction(), Direction::Prev);
    /// ```
    #[must_use]
    pub const fn with_direction(key: Key, dir: Direction) -> Self { Self { key, dir } }

    /// Borrow the cursor key.
    #[must_use]
    pub const fn key(&self) -> &Key { &self.key }

    /// Access the pagination direction.
    #[must_use]
    pub const fn direction(&self) -> Direction { self.dir }

    /// Consume the cursor and return the inner key.
    #[must_use]
    pub fn into_inner(self) -> Key { self.key }

    /// Decompose the cursor into its constituent parts (key and direction).
    ///
    /// # Examples
    ///
    /// ```
    /// use actix_v2a::pagination::{Cursor, Direction};
    ///
    /// let cursor = Cursor::with_direction("my-key", Direction::Prev);
    /// let (key, dir) = cursor.into_parts();
    /// assert_eq!(key, "my-key");
    /// assert_eq!(dir, Direction::Prev);
    /// ```
    #[must_use]
    pub fn into_parts(self) -> (Key, Direction) { (self.key, self.dir) }
}

impl<Key> Cursor<Key>
where
    Key: Serialize,
{
    /// Encode the cursor to an opaque base64url JSON token.
    ///
    /// # Errors
    ///
    /// Returns [`CursorError::Serialize`] when the cursor key cannot be
    /// serialized into JSON, or [`CursorError::TokenTooLong`] when its encoded
    /// token exceeds the shared cursor size limit.
    #[instrument(skip(self))]
    pub fn encode(&self) -> Result<String, CursorError> {
        encode_cursor(self).inspect_err(|error| {
            tracing::error!(error = %error, "cursor encoding failed");
        })
    }
}

impl<Key> Cursor<Key>
where
    Key: DeserializeOwned,
{
    /// Decode a cursor from an opaque base64url JSON token.
    ///
    /// # Errors
    ///
    /// Returns [`CursorError::TokenTooLong`] when `token` exceeds the accepted
    /// input size, [`CursorError::InvalidBase64`] when `token` is not valid
    /// base64url, [`CursorError::UnsupportedDirection`] when `dir` is present
    /// but unsupported, and [`CursorError::Deserialize`] when the decoded JSON
    /// does not match the expected cursor shape.
    #[instrument(skip(token))]
    pub fn decode(token: &str) -> Result<Self, CursorError> { decode_cursor(token) }
}

fn encode_cursor<Key>(cursor: &Cursor<Key>) -> Result<String, CursorError>
where
    Key: Serialize,
{
    let payload = serde_json::to_vec(cursor).map_err(|error| CursorError::Serialize {
        message: error.to_string(),
    })?;
    let token = URL_SAFE_NO_PAD.encode(payload);
    if token_exceeds_limit(token.len()) {
        return Err(CursorError::TokenTooLong {
            max_len: MAX_CURSOR_TOKEN_LEN,
        });
    }
    Ok(token)
}

fn decode_cursor<Key>(token: &str) -> Result<Cursor<Key>, CursorError>
where
    Key: DeserializeOwned,
{
    if token_exceeds_limit(token.len()) {
        return Err(CursorError::TokenTooLong {
            max_len: MAX_CURSOR_TOKEN_LEN,
        });
    }

    let payload = URL_SAFE_NO_PAD
        .decode(token)
        .or_else(|_| URL_SAFE.decode(token))
        .map_err(|error| CursorError::InvalidBase64 {
            message: error.to_string(),
        })?;
    let wire: CursorWire<Key> =
        serde_json::from_slice(&payload).map_err(|error| CursorError::Deserialize {
            message: error.to_string(),
        })?;
    Ok(Cursor {
        key: wire.key,
        dir: decode_direction(wire.dir)?,
    })
}

fn token_exceeds_limit(token_len: usize) -> bool { token_len > MAX_CURSOR_TOKEN_LEN }

fn direction_tag(direction: &WireDirection) -> DirectionTag {
    match direction {
        WireDirection::Absent => DirectionTag::Absent,
        WireDirection::Null => DirectionTag::Null,
        WireDirection::Present(value) => match value.as_str() {
            Some("Next") => DirectionTag::Next,
            Some("Prev") => DirectionTag::Prev,
            Some(_) | None => DirectionTag::Unsupported,
        },
    }
}

fn direction_for_tag(tag: DirectionTag) -> Option<Direction> {
    match tag {
        DirectionTag::Absent | DirectionTag::Next => Some(Direction::Next),
        DirectionTag::Prev => Some(Direction::Prev),
        DirectionTag::Null | DirectionTag::Unsupported => None,
    }
}

fn decode_direction(direction: WireDirection) -> Result<Direction, CursorError> {
    let tag = direction_tag(&direction);
    if let Some(decoded) = direction_for_tag(tag) {
        return Ok(decoded);
    }

    let label = match direction {
        WireDirection::Null => "null".to_owned(),
        WireDirection::Present(value) => value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned),
        WireDirection::Absent => "missing".to_owned(),
    };
    debug!(direction_kind = ?tag, "cursor direction validation failed");
    Err(CursorError::UnsupportedDirection { direction: label })
}

#[cfg(kani)]
mod proof;

#[cfg(test)]
mod tests;
