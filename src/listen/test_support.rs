//! Shared listen address vectors for downstream compatibility tests.
//!
//! This module is available under the crate's `test-support` feature and
//! adds no adapter or configuration dependencies.

/// Expected outcome for a listen address compatibility vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenAddressExpectation {
    /// Resolution returns this canonical socket address.
    Address(&'static str),
    /// The supplied host cannot be parsed as an IP literal.
    InvalidHost,
    /// The supplied port cannot be parsed as a `u16`.
    InvalidPort,
}

/// One input and expected outcome in the shared compatibility corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListenAddressVector {
    /// Short stable name for test diagnostics.
    pub name: &'static str,
    /// Host literal, or `None` when the setting is absent.
    pub host: Option<&'static str>,
    /// Port text, or `None` when the setting is absent.
    pub port: Option<&'static str>,
    /// Expected canonical socket address or typed parse failure.
    pub expected: ListenAddressExpectation,
}

/// Compatibility cases used by Actix-v2a and its consuming applications.
pub const LISTEN_ADDRESS_VECTORS: &[ListenAddressVector] = &[
    ListenAddressVector {
        name: "defaults",
        host: None,
        port: None,
        expected: ListenAddressExpectation::Address("0.0.0.0:8080"),
    },
    ListenAddressVector {
        name: "IPv4",
        host: Some("127.0.0.1"),
        port: Some("9000"),
        expected: ListenAddressExpectation::Address("127.0.0.1:9000"),
    },
    ListenAddressVector {
        name: "bare IPv6",
        host: Some("::1"),
        port: Some("8080"),
        expected: ListenAddressExpectation::Address("[::1]:8080"),
    },
    ListenAddressVector {
        name: "bracketed IPv6",
        host: Some("[::1]"),
        port: Some("8080"),
        expected: ListenAddressExpectation::Address("[::1]:8080"),
    },
    ListenAddressVector {
        name: "ephemeral port",
        host: None,
        port: Some("0"),
        expected: ListenAddressExpectation::Address("0.0.0.0:0"),
    },
    ListenAddressVector {
        name: "blank host",
        host: Some(""),
        port: None,
        expected: ListenAddressExpectation::InvalidHost,
    },
    ListenAddressVector {
        name: "host name",
        host: Some("localhost"),
        port: Some("8080"),
        expected: ListenAddressExpectation::InvalidHost,
    },
    ListenAddressVector {
        name: "host already includes a port",
        host: Some("[::1]:8080"),
        port: None,
        expected: ListenAddressExpectation::InvalidHost,
    },
    ListenAddressVector {
        name: "blank port",
        host: Some("127.0.0.1"),
        port: Some(" "),
        expected: ListenAddressExpectation::InvalidPort,
    },
    ListenAddressVector {
        name: "port above u16 maximum",
        host: Some("127.0.0.1"),
        port: Some("65536"),
        expected: ListenAddressExpectation::InvalidPort,
    },
];
