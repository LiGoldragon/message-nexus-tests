//! The tool that writes the Nexus's first Matrix file, run from the Message
//! package: the archive it writes is the one the Nexus reads, and it writes
//! none where one is there. Each scenario is in a sandbox of its own.

use capsule::signal::Session;
use message_contract::matrix::Configuration;
use message_nexus_tests::{package_binary, Sandbox};
use message_nexus_wire::matrix_file::MatrixFile;
use message_nexus_wire::MATRIX_FILE_NAME;
use std::process::Command;

fn tool(arguments: &[&str]) -> std::process::Output {
    Command::new(package_binary("message-configuration"))
        .args(arguments)
        .output()
        .expect("run the tool")
}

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
fn the_file_it_writes_is_the_matrix_the_nexus_reads() {
    let sandbox = Sandbox::new("configuration-written");
    let file = sandbox.path().join(MATRIX_FILE_NAME);
    let output = tool(&[file.to_str().expect("path"), "{ [ main second ] }"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        MatrixFile::at(&file).read().expect("the archive"),
        Some(configuration(&["main", "second"]))
    );
    // Its staging file, named after its process, is not left.
    assert_eq!(entries(sandbox.path()), vec![MATRIX_FILE_NAME.to_string()]);
}

#[test]
fn a_place_with_no_session_is_written_as_one_that_holds_none() {
    let sandbox = Sandbox::new("configuration-empty");
    let file = sandbox.path().join(MATRIX_FILE_NAME);
    let output = tool(&[file.to_str().expect("path"), "{ [] }"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        MatrixFile::at(&file).read().expect("the archive"),
        Some(configuration(&[]))
    );
}

#[test]
fn a_file_that_is_there_is_refused_and_left_as_it_is() {
    let sandbox = Sandbox::new("configuration-kept");
    let path = sandbox.path().join(MATRIX_FILE_NAME);
    MatrixFile::at(&path)
        .write(&configuration(&["main"]))
        .expect("a file");
    let before = std::fs::read(&path).expect("the file");
    let output = tool(&[path.to_str().expect("path"), "{ [ other ] }"]);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(std::fs::read(&path).expect("the file"), before);
    // A file of any other format is refused all the same.
    std::fs::write(&path, b"an earlier format").expect("written");
    let output = tool(&[path.to_str().expect("path"), "{ [ main ] }"]);
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read(&path).expect("the file"),
        b"an earlier format"
    );
    assert_eq!(entries(sandbox.path()), vec![MATRIX_FILE_NAME.to_string()]);
}

#[test]
fn what_is_not_a_configuration_writes_nothing() {
    let sandbox = Sandbox::new("configuration-refused");
    let file = sandbox.path().join(MATRIX_FILE_NAME);
    let path = file.to_str().expect("path");
    for text in [
        "{ main }",
        "[ main ]",
        "{ [ main ] extra }",
        "main",
        "{ [ { main } ] }",
    ] {
        let output = tool(&[path, text]);
        assert!(!output.status.success(), "{text}: {output:?}");
    }
    assert!(!file.exists());
    // Without the file or the Configuration, or with more, it is a usage.
    assert!(!tool(&[]).status.success());
    assert!(!tool(&[path]).status.success());
    assert!(!tool(&[path, "{ [ main ] }", "extra"]).status.success());
    assert_eq!(entries(sandbox.path()), Vec::<String>::new());
}

#[test]
fn a_directory_that_is_not_there_is_not_made() {
    let sandbox = Sandbox::new("configuration-absent-directory");
    let file = sandbox.path().join("absent").join(MATRIX_FILE_NAME);
    let output = tool(&[file.to_str().expect("path"), "{ [ main ] }"]);
    assert!(!output.status.success(), "{output:?}");
    assert!(!sandbox.path().join("absent").exists());
}
