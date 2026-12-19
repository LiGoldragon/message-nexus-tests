//! The Message Nexus's wire, through the public surface of
//! `message-nexus-wire`: the names of its sockets and of its Matrix file, and
//! the places it finds the sockets of the Capsule Nexus and of the Codex
//! Harness Nexus in.

use shared_translator::placement::Place;
use shared_translator::{PlaceName, Runtime, State};

#[test]
fn sockets_are_named_after_the_message_nexus() {
    let names = message_nexus_wire::socket_names();
    assert_eq!(names.public_nexus_socket.0, "message.sock");
    assert_eq!(names.meta_nexus_socket.0, "message-meta.sock");
    assert_eq!(names.public_translator_socket.0, "message-translator.sock");
    assert_eq!(
        names.meta_translator_socket.0,
        "message-meta-translator.sock"
    );
}

#[test]
fn the_matrix_file_is_named_for_the_message_nexus() {
    assert_eq!(
        message_nexus_wire::MATRIX_FILE_NAME,
        "message-matrix.signal"
    );
}

fn place() -> Place {
    Place {
        place_name: PlaceName("main".into()),
        runtime: Runtime("/run/user/1000/nexus/main".into()),
        state: State("/home/li/.local/state/nexus/main".into()),
    }
}

/// The Nexus finds the two it calls in its own place's runtime directory,
/// each named after its own name, not the Message Nexus's.
#[test]
fn the_sockets_it_calls_are_found_in_the_same_place() {
    let place = place();
    assert_eq!(
        message_nexus_wire::capsule_socket(&place),
        std::path::PathBuf::from("/run/user/1000/nexus/main/capsule.sock")
    );
    assert_eq!(
        message_nexus_wire::codex_socket(&place),
        std::path::PathBuf::from("/run/user/1000/nexus/main/codex-harness.sock")
    );
}
