use prost::Message;

use crate::proto::{Initialize, Notification};

#[test]
fn accepts_legacy_initialize_without_retaining_cloud_credentials() {
    let legacy_handshake = b"\x0a\x05token\x12\x03uid\x1a\x03u@x";

    let initialize = Initialize::decode(legacy_handshake.as_slice()).unwrap();

    assert_eq!(initialize.encode_to_vec(), Vec::<u8>::new());
}

#[test]
fn ignores_legacy_authenticate_notification() {
    let legacy_notification = b"\x12\x07\x0a\x05token";

    let notification = Notification::decode(legacy_notification.as_slice()).unwrap();

    assert_eq!(notification.message, None);
}
