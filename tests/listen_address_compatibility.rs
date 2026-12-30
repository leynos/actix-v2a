//! Exercise listen address compatibility vectors through the public crate API.

#![cfg(feature = "test-support")]

use actix_v2a::{
    ListenAddressError,
    listen::test_support::{LISTEN_ADDRESS_VECTORS, ListenAddressExpectation},
    parse_listen_ip,
    resolve_listen_address,
};

#[test]
fn shared_vectors_hold_at_the_public_boundary() {
    for vector in LISTEN_ADDRESS_VECTORS {
        let actual = resolve_listen_address(
            vector.host.map(parse_listen_ip),
            vector.port.map(str::parse::<u16>),
        );
        let matches_expectation = match (vector.expected, &actual) {
            (ListenAddressExpectation::Address(expected), Ok(address)) => {
                address.to_string() == expected
            }
            (ListenAddressExpectation::InvalidHost, Err(ListenAddressError::InvalidHost(_))) => {
                true
            }
            (ListenAddressExpectation::InvalidPort, Err(ListenAddressError::InvalidPort(_))) => {
                true
            }
            _ => false,
        };
        assert!(
            matches_expectation,
            "listen vector {} expected {:?}, received {:?}",
            vector.name, vector.expected, actual
        );
    }
}
