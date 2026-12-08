use std::io::{self, ErrorKind};
use std::time::Duration;

use super::{BACKOFF, OUT_OF_RESOURCES, pause_for};

#[test]
fn accepts_again_at_once_after_a_client_gives_up() {
    for kind in [ErrorKind::ConnectionAborted, ErrorKind::ConnectionReset, ErrorKind::Interrupted] {
        assert_eq!(pause_for(&io::Error::from(kind)), Some(Duration::ZERO), "{kind:?}");
    }
}

#[test]
fn backs_off_when_the_process_runs_out_of_descriptors_or_memory() {
    for code in OUT_OF_RESOURCES {
        assert_eq!(pause_for(&io::Error::from_raw_os_error(code)), Some(BACKOFF), "{code}");
    }
    assert_eq!(pause_for(&io::Error::from(ErrorKind::OutOfMemory)), Some(BACKOFF));
}

#[test]
fn stops_on_an_error_it_cannot_recover_from() {
    assert_eq!(pause_for(&io::Error::from(ErrorKind::PermissionDenied)), None);
    assert_eq!(pause_for(&io::Error::other("closed")), None);
}
