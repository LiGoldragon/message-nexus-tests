//! The Matrix and the file it is kept in, through the public surface of
//! `message-nexus-wire`: what is written is what is read, no file is none, a
//! file of another format is refused, and the first Matrix is created only
//! where there is none. Each scenario on the filesystem is in a sandbox of its
//! own.

use capsule::signal::Session;
use message_contract::matrix::Configuration;
use message_nexus_tests::Sandbox;
use message_nexus_wire::matrix_file::{MatrixFile, MatrixFileError};
use message_nexus_wire::MATRIX_FILE_NAME;
use signal::{ByteViewable, Signalizable};

fn configuration(sessions: &[&str]) -> Configuration {
    Configuration {
        session_vector: sessions
            .iter()
            .map(|session| Session((*session).into()))
            .collect(),
    }
}

fn entries(directory: &std::path::Path) -> Vec<String> {
    let mut entries: Vec<String> = std::fs::read_dir(directory)
        .expect("the directory")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    entries.sort();
    entries
}

#[test]
fn the_file_of_a_place_is_in_its_state_directory() {
    let sandbox = Sandbox::new("file-in-state");
    MatrixFile::in_state(sandbox.path())
        .write(&configuration(&["main"]))
        .expect("written");
    assert_eq!(entries(sandbox.path()), vec![MATRIX_FILE_NAME.to_string()]);
}

#[test]
fn what_is_written_is_what_is_read() {
    let sandbox = Sandbox::new("file-roundtrip");
    let file = MatrixFile::in_state(sandbox.path());
    for sessions in [vec!["main"], vec!["main", "second", "third"], vec![]] {
        file.write(&configuration(&sessions)).expect("written");
        assert_eq!(file.read().expect("read"), Some(configuration(&sessions)));
    }
    // The staging file is renamed over the file, and none is left.
    assert_eq!(entries(sandbox.path()), vec![MATRIX_FILE_NAME.to_string()]);
}

#[test]
fn where_there_is_no_file_there_is_no_matrix() {
    let sandbox = Sandbox::new("file-none");
    assert_eq!(
        MatrixFile::in_state(sandbox.path())
            .read()
            .expect("no refusal"),
        None
    );
}

#[test]
fn a_write_replaces_the_file_whole() {
    let sandbox = Sandbox::new("file-replace");
    let file = MatrixFile::in_state(sandbox.path());
    file.write(&configuration(&["a", "b", "c", "d"]))
        .expect("written");
    file.write(&configuration(&["e"])).expect("written");
    assert_eq!(file.read().expect("read"), Some(configuration(&["e"])));
}

#[test]
fn a_file_of_another_format_is_refused() {
    let sandbox = Sandbox::new("file-other-format");
    let path = sandbox.path().join(MATRIX_FILE_NAME);
    let file = MatrixFile::at(&path);
    let archive = configuration(&["main", "second"])
        .signalize()
        .expect("archived");
    let whole = archive.bytes().to_vec();
    for (label, bytes) in [
        ("text", b"an earlier format".to_vec()),
        ("empty", Vec::new()),
        ("cut short", whole[..whole.len() / 2].to_vec()),
        ("too long", [whole.clone(), vec![0xff; 64]].concat()),
    ] {
        std::fs::write(&path, &bytes).expect("a file");
        assert!(
            matches!(file.read(), Err(MatrixFileError::Unarchived { .. })),
            "{label}: {:?}",
            file.read()
        );
        // The file is left as it was.
        assert_eq!(std::fs::read(&path).expect("the file"), bytes, "{label}");
    }
}

#[test]
fn a_path_that_cannot_be_read_is_not_no_file() {
    let sandbox = Sandbox::new("file-unreachable");
    // A directory where the file would be.
    let path = sandbox.path().join(MATRIX_FILE_NAME);
    std::fs::create_dir(&path).expect("a directory");
    assert!(matches!(
        MatrixFile::at(&path).read(),
        Err(MatrixFileError::Unreachable { .. })
    ));
    // A directory that is not there cannot be written in.
    assert!(matches!(
        MatrixFile::at(sandbox.path().join("absent").join(MATRIX_FILE_NAME))
            .write(&configuration(&["main"])),
        Err(MatrixFileError::Unreachable { .. })
    ));
}

#[test]
fn the_first_matrix_is_created_only_where_there_is_none() {
    let sandbox = Sandbox::new("file-create");
    let file = MatrixFile::in_state(sandbox.path());
    file.create(&configuration(&["main"])).expect("created");
    assert_eq!(file.read().expect("read"), Some(configuration(&["main"])));
    // The tool's own staging file, named after its process, is removed.
    assert_eq!(entries(sandbox.path()), vec![MATRIX_FILE_NAME.to_string()]);
    // A file there is found first, and nothing is written over it.
    let before = std::fs::read(sandbox.path().join(MATRIX_FILE_NAME)).expect("the file");
    assert!(matches!(
        file.create(&configuration(&["other"])),
        Err(MatrixFileError::Present { .. })
    ));
    assert_eq!(
        std::fs::read(sandbox.path().join(MATRIX_FILE_NAME)).expect("the file"),
        before
    );
    assert_eq!(entries(sandbox.path()), vec![MATRIX_FILE_NAME.to_string()]);
}

#[test]
fn a_file_of_any_kind_there_is_not_created_over() {
    let sandbox = Sandbox::new("file-create-present");
    let path = sandbox.path().join(MATRIX_FILE_NAME);
    let file = MatrixFile::at(&path);
    // A file of another format.
    std::fs::write(&path, b"an earlier format").expect("a file");
    assert!(matches!(
        file.create(&configuration(&["main"])),
        Err(MatrixFileError::Present { .. })
    ));
    assert_eq!(
        std::fs::read(&path).expect("the file"),
        b"an earlier format"
    );
    // A directory, and a link that leads nowhere.
    std::fs::remove_file(&path).expect("removed");
    std::fs::create_dir(&path).expect("a directory");
    assert!(matches!(
        file.create(&configuration(&["main"])),
        Err(MatrixFileError::Present { .. })
    ));
    std::fs::remove_dir(&path).expect("removed");
    std::os::unix::fs::symlink(sandbox.path().join("nowhere"), &path).expect("a link");
    assert!(matches!(
        file.create(&configuration(&["main"])),
        Err(MatrixFileError::Present { .. })
    ));
    assert_eq!(entries(sandbox.path()), vec![MATRIX_FILE_NAME.to_string()]);
}

#[test]
fn the_nexus_staging_file_is_not_the_tools() {
    let sandbox = Sandbox::new("file-staging");
    let file = MatrixFile::in_state(sandbox.path());
    // A file of the Nexus's own staging name, left there by a Nexus writing
    // at that moment, is not touched by the tool's first Matrix.
    let next = sandbox.path().join(format!("{MATRIX_FILE_NAME}.next"));
    std::fs::write(&next, b"the Nexus's, half written").expect("a file");
    file.create(&configuration(&["main"])).expect("created");
    assert_eq!(
        std::fs::read(&next).expect("the Nexus's file"),
        b"the Nexus's, half written"
    );
    assert_eq!(file.read().expect("read"), Some(configuration(&["main"])));
}

#[test]
fn an_error_tells_the_path() {
    let sandbox = Sandbox::new("file-error-text");
    let path = sandbox.path().join(MATRIX_FILE_NAME);
    std::fs::write(&path, b"an earlier format").expect("a file");
    let told = MatrixFile::at(&path).read().unwrap_err().to_string();
    assert!(
        told.contains(&path.to_string_lossy().into_owned()),
        "{told}"
    );
    assert!(told.contains("another one is not read"), "{told}");
    let told = MatrixFile::at(&path)
        .create(&configuration(&[]))
        .unwrap_err()
        .to_string();
    assert!(told.contains("only the Nexus writes over it"), "{told}");
}
