//! The Message package run as the pair it is: its Nexus and its translator
//! started together in a place of their own, and the package's own client
//! asking. What the Nexus does at its start is seen from outside: its public
//! socket, what the processes say, and what the clients are answered. No
//! Capsule Nexus or Codex Harness Nexus is in the place: the Nexus leaves out
//! the threads of one that cannot be reached, and says so. Each scenario's
//! place, sockets and file are in a sandbox of its own, and its processes are
//! ended with it.

use capsule::signal::Session;
use message_contract::matrix::Configuration;
use message_nexus_tests::{package_binary, Sandbox};
use message_nexus_wire::matrix_file::MatrixFile;
use nix::errno::Errno;
use nix::sys::signal::{killpg, Signal};
use nix::unistd::Pid;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a scenario waits for what its processes do.
const WAIT: Duration = Duration::from_secs(30);

/// One place of the pair: its runtime and state directories, and the
/// directories the package's commands look for it in, in a sandbox. Its
/// names are short, as a Unix socket's path is.
struct Place {
    sandbox: Sandbox,
    name: &'static str,
}

impl Place {
    fn new(label: &str) -> Self {
        let place = Self {
            sandbox: Sandbox::new(label),
            name: "p",
        };
        for directory in [place.runtime(), place.state(), place.configuration()] {
            std::fs::create_dir_all(directory).expect("a place's directory");
        }
        std::fs::write(
            place.configuration().join("message.datom"),
            format!("{{ {} }}\n", place.name),
        )
        .expect("the place's name");
        place
    }

    fn runtime(&self) -> PathBuf {
        self.sandbox.path().join("run/nexus").join(self.name)
    }

    fn state(&self) -> PathBuf {
        self.sandbox.path().join("state/nexus").join(self.name)
    }

    /// Where the package's commands read the place's name.
    fn configuration(&self) -> PathBuf {
        self.sandbox.path().join("config/nexus")
    }

    fn matrix_file(&self) -> MatrixFile {
        MatrixFile::in_state(&self.state())
    }

    fn matrix_path(&self) -> PathBuf {
        self.state().join(message_nexus_wire::MATRIX_FILE_NAME)
    }

    /// The public socket the Nexus opens when it has read its Matrix.
    fn public_socket(&self) -> PathBuf {
        self.runtime()
            .join(&message_nexus_wire::socket_names().public_nexus_socket.0)
    }

    fn command(&self, binary: &str) -> Command {
        let mut command = Command::new(package_binary(binary));
        command
            .env("XDG_RUNTIME_DIR", self.sandbox.path().join("run"))
            .env("XDG_STATE_HOME", self.sandbox.path().join("state"))
            .env("XDG_CONFIG_HOME", self.sandbox.path().join("config"));
        command
    }

    /// What a command of the package said to its end, standard output alone,
    /// with its whitespace made single spaces.
    fn said(&self, binary: &str, argument: &str) -> String {
        let output = self
            .command(binary)
            .arg(argument)
            .output()
            .expect("the client");
        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The pair, started: both its processes are ended with it.
    fn pair(&self) -> Pair {
        let log = self.sandbox.path().join("pair.log");
        let file = std::fs::File::create(&log).expect("a log");
        let child = self
            .command("message-pair")
            .arg(format!(
                "{{ {} {} {} }}",
                self.name,
                self.runtime().display(),
                self.state().display()
            ))
            .stdin(Stdio::null())
            // A group of its own, so that its Nexus and its translator are
            // ended with it.
            .process_group(0)
            .stdout(file.try_clone().expect("a log"))
            .stderr(file)
            .spawn()
            .expect("start the pair");
        Pair { child, log }
    }

    /// The pair, started and waited for until its public socket is open.
    fn open_pair(&self) -> Pair {
        let pair = self.pair();
        assert!(waited(|| self.public_socket().exists()), "{}", pair.said());
        pair
    }
}

struct Pair {
    child: Child,
    log: PathBuf,
}

impl Pair {
    /// What the pair said, standard output and error together.
    fn said(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Pair {
    /// Ends the pair's whole group, as the translator's own contract crate
    /// ends the group of a process it started: one `killpg`, then the wait
    /// for the pair's own process, which is done whatever `killpg` answers. A group
    /// already gone (`ESRCH`) has nothing left to end; any other failure, of
    /// `killpg` or of the wait, is told.
    fn ended(&mut self) -> Result<(), String> {
        let group = i32::try_from(self.child.id())
            .map_err(|error| format!("the pair's process id is not a group: {error}"))?;
        // The leader is reaped whatever `killpg` answers, so a failure to end
        // the group does not also leave the pair's own process unreaped.
        let ended = match killpg(Pid::from_raw(group), Signal::SIGKILL) {
            Ok(()) | Err(Errno::ESRCH) => Ok(()),
            Err(errno) => Err(format!("killpg of the pair's group {group}: {errno}")),
        };
        let waited = self
            .child
            .wait()
            .map(|_| ())
            .map_err(|error| format!("the wait for the pair's process {group}: {error}"));
        match (ended, waited) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(failure), Ok(())) | (Ok(()), Err(failure)) => Err(failure),
            (Err(killed), Err(waited)) => Err(format!("{killed}; {waited}")),
        }
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        // A failure is told on standard error, and the scenario goes on: a
        // panic here would abort a scenario that is already panicking.
        if let Err(failure) = self.ended() {
            eprintln!("the pair was not ended: {failure}");
        }
    }
}

/// A process of a group, as `/proc` shows it: its id and the name of its
/// executable.
#[derive(Debug, PartialEq, Eq)]
struct Member {
    process: u32,
    executable: String,
}

/// The processes still running in the group `group`, found in `/proc`; a
/// process that has ended and is only waiting to be reaped is not running.
fn running_in(group: u32) -> Vec<Member> {
    let mut members = Vec::new();
    for entry in std::fs::read_dir("/proc").expect("/proc").flatten() {
        let Some(process) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        // The fields after the name, which is in parentheses and may hold
        // any character: the state, the parent, then the group.
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some((_, fields)) = stat.rsplit_once(')') else {
            continue;
        };
        let mut fields = fields.split_whitespace();
        let (state, _parent, process_group) = (fields.next(), fields.next(), fields.next());
        if state == Some("Z") || state == Some("X") || process_group != Some(&group.to_string()) {
            continue;
        }
        let executable = std::fs::read_link(entry.path().join("exe"))
            .ok()
            .and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        members.push(Member {
            process,
            executable,
        });
    }
    members
}

/// Waits until `condition` holds, and says whether it did within `WAIT`.
fn waited(mut condition: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn configuration(sessions: &[&str]) -> Configuration {
    Configuration {
        session_vector: sessions
            .iter()
            .map(|session| Session((*session).into()))
            .collect(),
    }
}

#[test]
fn a_place_with_no_matrix_file_starts_and_holds_no_session() {
    let place = Place::new("pn");
    assert!(!place.matrix_path().exists());
    let pair = place.open_pair();
    // Nothing runs: no Capsule or Codex Harness Nexus is in the place.
    assert_eq!(place.said("message", "List"), "Listed.[]");
    assert_eq!(
        place.said(
            "message",
            "Send.{ { Loom Spiritual.Higher } { Ethos Spiritual.Higher } Notice.«The fix is landed.» }"
        ),
        "Down.{ Ethos Spiritual.Higher }"
    );
    // No session is configured, so the Capsule is not called; the Codex
    // Harness Nexus is, and is reported as not answering.
    let said = pair.said();
    assert!(
        said.contains("the Codex Harness Nexus did not list its sessions"),
        "{said}"
    );
    assert!(!said.contains("the Capsule did not list"), "{said}");
    // Starting wrote no file.
    assert!(!place.matrix_path().exists());
}

#[test]
fn the_sessions_of_the_matrix_file_are_read_at_the_start() {
    let place = Place::new("ps");
    place
        .matrix_file()
        .write(&configuration(&["main", "second"]))
        .expect("a Matrix file");
    let pair = place.open_pair();
    assert_eq!(place.said("message", "List"), "Listed.[]");
    // Each Herdr session was asked of the Capsule, which is not there.
    let said = pair.said();
    assert!(said.contains("the Session main"), "{said}");
    assert!(said.contains("the Session second"), "{said}");
}

#[test]
fn the_first_file_the_tool_writes_is_the_one_the_nexus_starts_from() {
    let place = Place::new("pt");
    let written = place
        .command("message-configuration")
        .arg(place.matrix_path())
        .arg("{ [ main ] }")
        .output()
        .expect("the tool");
    assert!(written.status.success(), "{written:?}");
    let pair = place.open_pair();
    assert_eq!(place.said("message", "List"), "Listed.[]");
    let said = pair.said();
    assert!(said.contains("the Session main"), "{said}");
    assert!(!said.contains("the Session second"), "{said}");
}

#[test]
fn a_configure_replaces_the_sessions_and_writes_the_file_the_next_start_reads() {
    let place = Place::new("pc");
    let pair = place.open_pair();
    assert_eq!(
        place.said("message-meta", "Configure.[ main second ]"),
        "Configured.[ main second ]"
    );
    assert_eq!(
        place.matrix_file().read().expect("the file"),
        Some(configuration(&["main", "second"]))
    );
    assert_eq!(place.said("message", "List"), "Listed.[]");
    assert!(
        pair.said().contains("the Session second"),
        "{}",
        pair.said()
    );
    // Replaces, and does not add.
    assert_eq!(
        place.said("message-meta", "Configure.[ third ]"),
        "Configured.[ third ]"
    );
    assert_eq!(
        place.matrix_file().read().expect("the file"),
        Some(configuration(&["third"]))
    );
    drop(pair);
    // A pair started again in the place holds what was kept.
    let _ = std::fs::remove_file(place.public_socket());
    let again = place.open_pair();
    assert_eq!(place.said("message", "List"), "Listed.[]");
    assert!(
        again.said().contains("the Session third"),
        "{}",
        again.said()
    );
    assert!(
        !again.said().contains("the Session main"),
        "{}",
        again.said()
    );
}

#[test]
fn the_nexus_does_not_start_on_a_matrix_file_of_another_format() {
    let place = Place::new("pu");
    std::fs::write(place.matrix_path(), b"an earlier format").expect("a file");
    let mut pair = place.pair();
    // The Nexus ends, and with it the pair, saying why.
    assert!(
        waited(|| pair.child.try_wait().expect("the pair").is_some()),
        "{}",
        pair.said()
    );
    assert!(!pair.child.try_wait().expect("the pair").unwrap().success());
    let said = pair.said();
    assert!(
        said.contains("Message Nexus cannot read its Matrix"),
        "{said}"
    );
    assert!(said.contains("another one is not read"), "{said}");
    // No socket was opened, and the file is left as it was.
    assert!(!place.public_socket().exists());
    assert_eq!(
        std::fs::read(place.matrix_path()).expect("the file"),
        b"an earlier format"
    );
}

#[test]
fn a_dropped_pair_leaves_no_nexus_or_translator_process_behind() {
    let place = Place::new("pd");
    let pair = place.open_pair();
    let group = pair.child.id();
    // The Nexus is up when its public socket is open, and the translator it
    // asked is up with it.
    let running = running_in(group);
    for executable in ["message-nexus", "message-translator"] {
        assert!(
            running.iter().any(|member| member.executable == executable),
            "no {executable} in the pair's group: {running:?}\n{}",
            pair.said()
        );
    }
    drop(pair);
    assert!(
        waited(|| running_in(group).is_empty()),
        "left behind: {:?}",
        running_in(group)
    );
}
