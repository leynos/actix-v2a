//! Resolve typed listen settings into a socket address.
//!
//! Configuration precedence stays in each application. This module parses
//! IP literals, applies shared defaults, and returns a typed error for an
//! explicitly invalid host or port before the caller binds a listener.

use std::{
    net::{AddrParseError, IpAddr, Ipv4Addr, SocketAddr},
    num::ParseIntError,
};

use thiserror::Error;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

/// Default port used when an application has no port setting.
pub const DEFAULT_LISTEN_PORT: u16 = 8080;

const DEFAULT_LISTEN_IP: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

/// An explicit listen setting could not be parsed.
#[derive(Debug, Error)]
pub enum ListenAddressError {
    /// The configured host was not a supported IP literal.
    #[error("listen host must be an IPv4 or IPv6 address")]
    InvalidHost(#[source] AddrParseError),
    /// The configured port was not an unsigned 16-bit integer.
    #[error("listen port must be an integer from 0 to 65535")]
    InvalidPort(#[source] ParseIntError),
}

/// Parse an IPv4 or IPv6 literal used as a listen host.
///
/// Bare IPv4 and IPv6 values are accepted. Brackets are also accepted around
/// IPv6 literals so existing `HOST=[::1]` settings remain valid when the port
/// is configured separately. Host names and values that include a port are
/// rejected. No DNS lookup is performed.
///
/// # Examples
///
/// ```
/// use std::net::{IpAddr, Ipv6Addr};
///
/// use actix_v2a::parse_listen_ip;
///
/// let host = parse_listen_ip("[::1]").expect("bracketed IPv6 is supported");
/// assert_eq!(
///     host,
///     IpAddr::V6(Ipv6Addr::LOCALHOST),
///     "bracketed IPv6 should parse as an IP literal"
/// );
/// ```
pub fn parse_listen_ip(value: &str) -> Result<IpAddr, AddrParseError> {
    if value.starts_with('[') && value.ends_with(']') {
        return format!("{value}:0")
            .parse::<SocketAddr>()
            .map(|address| address.ip());
    }

    value.parse()
}

/// Resolve optional, already-selected host and port settings.
///
/// Call this after the application configuration layer has applied its own
/// source precedence. Preserve parse failures in each optional result so an
/// explicit blank or malformed setting cannot select a default. Host parse
/// failures take precedence when both fields are invalid.
///
/// A missing host uses `0.0.0.0`, and a missing port uses
/// [`DEFAULT_LISTEN_PORT`]. Port zero is valid and asks the operating system
/// to select an ephemeral port.
///
/// # Errors
///
/// Returns [`ListenAddressError::InvalidHost`] or
/// [`ListenAddressError::InvalidPort`] when a supplied parse result is an
/// error.
///
/// # Examples
///
/// ```
/// use std::net::{IpAddr, Ipv4Addr, SocketAddr};
///
/// use actix_v2a::resolve_listen_address;
///
/// let address =
///     resolve_listen_address(None, None).expect("missing settings use the shared defaults");
/// assert_eq!(
///     address,
///     SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8080),
///     "missing fields should use the shared defaults"
/// );
/// ```
pub fn resolve_listen_address(
    host: Option<Result<IpAddr, AddrParseError>>,
    port: Option<Result<u16, ParseIntError>>,
) -> Result<SocketAddr, ListenAddressError> {
    let ip = host
        .transpose()
        .map_err(ListenAddressError::InvalidHost)?
        .unwrap_or(DEFAULT_LISTEN_IP);
    let port = port
        .transpose()
        .map_err(ListenAddressError::InvalidPort)?
        .unwrap_or(DEFAULT_LISTEN_PORT);

    Ok(SocketAddr::new(ip, port))
}

#[cfg(kani)]
mod verification {
    //! Kani proofs for defaulting, valid ports, and explicit parse failures.

    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    use super::{ListenAddressError, resolve_listen_address};

    #[kani::proof]
    fn missing_settings_select_shared_defaults() {
        let address = resolve_listen_address(None, None);
        assert!(
            address.is_ok(),
            "missing settings must resolve successfully"
        );
        if let Ok(address) = address {
            assert_eq!(
                address,
                SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8080),
                "missing settings must select 0.0.0.0:8080"
            );
        }
    }

    #[kani::proof]
    fn every_valid_port_is_preserved() {
        let port: u16 = kani::any();
        let address =
            resolve_listen_address(Some(Ok(IpAddr::V4(Ipv4Addr::LOCALHOST))), Some(Ok(port)));
        assert!(address.is_ok(), "typed valid fields must resolve");
        if let Ok(address) = address {
            assert_eq!(address.port(), port, "resolved port must equal input");
        }
    }

    #[kani::proof]
    fn invalid_host_cannot_select_the_default() {
        let host = "not-an-ip".parse();
        assert!(host.is_err(), "negative host control must fail to parse");
        let address = resolve_listen_address(Some(host), None);
        assert!(
            matches!(address, Err(ListenAddressError::InvalidHost(_))),
            "invalid host must remain an explicit error"
        );
    }

    #[kani::proof]
    fn invalid_port_cannot_select_the_default() {
        let port = "65536".parse();
        assert!(port.is_err(), "out-of-range port must fail to parse");
        let address = resolve_listen_address(None, Some(port));
        assert!(
            matches!(address, Err(ListenAddressError::InvalidPort(_))),
            "invalid port must remain an explicit error"
        );
    }
}

#[cfg(test)]
mod tests {
    //! Check shared startup vectors and generated socket address round trips.

    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

    use proptest::prelude::*;

    use super::{ListenAddressError, parse_listen_ip, resolve_listen_address};
    use crate::listen::test_support::{LISTEN_ADDRESS_VECTORS, ListenAddressExpectation};

    #[test]
    fn shared_vectors_preserve_defaults_and_parse_errors() {
        for vector in LISTEN_ADDRESS_VECTORS {
            let actual = resolve_listen_address(
                vector.host.map(parse_listen_ip),
                vector.port.map(str::parse::<u16>),
            );
            let matches_expectation = match (vector.expected, &actual) {
                (ListenAddressExpectation::Address(expected), Ok(address)) => {
                    address.to_string() == expected
                }
                (
                    ListenAddressExpectation::InvalidHost,
                    Err(ListenAddressError::InvalidHost(_)),
                ) => true,
                (
                    ListenAddressExpectation::InvalidPort,
                    Err(ListenAddressError::InvalidPort(_)),
                ) => true,
                _ => false,
            };
            assert!(
                matches_expectation,
                "listen vector {} expected {:?}, received {:?}",
                vector.name, vector.expected, actual
            );
        }
    }

    #[test]
    fn host_parse_errors_take_precedence_when_both_fields_are_invalid() {
        let result =
            resolve_listen_address(Some(parse_listen_ip("not-an-ip")), Some("65536".parse()));

        assert!(
            matches!(result, Err(ListenAddressError::InvalidHost(_))),
            "host failures should be reported before port failures"
        );
    }

    proptest! {
        #[test]
        fn valid_presence_combinations_match_socket_addr(
            ipv6 in any::<bool>(),
            ipv4_octets in any::<[u8; 4]>(),
            ipv6_octets in any::<[u8; 16]>(),
            include_host in any::<bool>(),
            include_port in any::<bool>(),
            port in any::<u16>(),
        ) {
            let generated_ip = if ipv6 {
                IpAddr::V6(Ipv6Addr::from(ipv6_octets))
            } else {
                IpAddr::V4(Ipv4Addr::from(ipv4_octets))
            };
            let expected_ip = if include_host {
                generated_ip
            } else {
                IpAddr::V4(Ipv4Addr::UNSPECIFIED)
            };
            let expected_port = if include_port { port } else { 8080 };
            let host = include_host.then_some(Ok(generated_ip));
            let configured_port = include_port.then_some(Ok(port));

            let resolved = resolve_listen_address(host, configured_port)
                .expect("generated typed settings must resolve");
            let expected = SocketAddr::new(expected_ip, expected_port);
            let oracle = expected
                .to_string()
                .parse::<SocketAddr>()
                .expect("standard socket parser must accept its display form");

            prop_assert_eq!(resolved, oracle, "typed settings must round-trip through std::net");
        }

        #[test]
        fn generated_invalid_hosts_never_select_a_default(suffix in "[a-z]{1,20}") {
            let host = format!("invalid-host-{suffix}");
            let result = resolve_listen_address(Some(parse_listen_ip(&host)), None);

            prop_assert!(
                matches!(result, Err(ListenAddressError::InvalidHost(_))),
                "invalid host {:?} must remain an error",
                host
            );
        }

        #[test]
        fn generated_invalid_ports_never_select_a_default(suffix in "[a-z]{1,20}") {
            let port = format!("invalid-{suffix}").parse::<u16>();
            let result = resolve_listen_address(None, Some(port));

            prop_assert!(
                matches!(result, Err(ListenAddressError::InvalidPort(_))),
                "invalid generated port must remain an error"
            );
        }
    }
}
