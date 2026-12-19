# Message Nexus tests

The tests of the [Message Nexus](https://github.com/LiGoldragon/message-nexus)
0.2.1, apart from its code. They run through the public surface of its crates
(`message-contract`, `message-nexus-wire`, `message-nexus-daemon`,
`message-nexus-translator`, with `message` and `loom`), taken by git at the one
rev the workspace pins, and through the Message package built from that same
rev. Each scenario that touches the filesystem holds a `Sandbox`
(`src/lib.rs`): a directory of its own under the temporary directory, removed
when the scenario ends.

The pin is written in the workspace dependencies of `Cargo.toml`: the
message-nexus crates at `353ac02`, the commit of 0.2.1. The shared libraries
(the Capsule's contract at capsule-nexus `e2edf14`, the Codex Harness Nexus's
contract at codex-harness-nexus `8592cec`, the harness library at `1baa0d9`,
signal, nexus, translator, datom-codec) are pinned at the revs the
message-nexus repository holds.

The Capsule and the Codex Harness Nexus depend on `message` and `loom` by git
rev `2192306` of message-nexus; the Nexus holds them at `353ac02`. A
`[patch."https://github.com/LiGoldragon/message-nexus"]` sends every rev to the
one, so one Message and one ThreadName are in the build. Cargo refuses a patch
that names the patched URL, so every message-nexus crate here is taken as
`https://www.github.com/LiGoldragon/message-nexus`, a URL Cargo does not take
for `https://github.com/LiGoldragon/message-nexus`, the repository the Capsule
and Codex name.

A new message-nexus commit is tested by changing that rev (the dependencies and
the patch), then `cargo update -p message-contract` (the lock) and
`nix run github:LiGoldragon/build-base#crate2nix -- generate` (`Cargo.nix`).

## What runs

- `tests/daemon.rs`: the Nexus (`Messaging`) answering the public and the meta
  signal over a scripted emitter (`Emitter`) and scripted calls to the Capsule
  and the Codex Harness Nexus (`Calling`), read as it tells it and by what it
  asked. A List: the Claude panes that have a thread name and the Codex
  sessions Up, the panes of other harnesses, the panes with no name and the
  sessions Down left out; each Herdr session configured asked of the Capsule;
  a Capsule or a Codex that does not answer or refuses leaving out only its
  own threads. A Send: Down where the receiver is not running, with nothing
  minted and nothing sent; a Prompt to a Claude thread's pane and a Send to a
  Codex thread's session, then Sent with the minted id; each kind of request
  as its kind of Message, a Letter of the sender, the id and the text; a
  Result carrying its own id and minting nothing; Unminted, Unprompted and
  Refused giving Refused with the code; Codex Down or Unknown giving Down;
  no outcome giving Unobserved; the threads found afresh by each Send. The
  meta Configure replacing the sessions and writing the file, a Nexus with no
  file holding no session, and a file that cannot be written reported while
  the Nexus goes on.
- `tests/matrix_file.rs`: the Matrix written and read back, no file read as
  none, a file of another format refused (text, empty, cut short, too long),
  the first Matrix created only where there is none, and the staging files: each
  writer stages in a file of its own beside the Matrix file, named by the
  temporary-file library, so nothing of it is left beside the file, the file of
  another writer (or of an earlier version's `.next`) is not touched, a first
  Matrix is refused where a file is there, and writers at once lose nothing.
- `tests/lanes.rs`: the Nexus's real `Lanes` against a fake peer listening on a
  Unix socket in the sandbox, which reads the greeting and the query with the
  signal library's own framing and answers as a Nexus does: a peer on another
  digest refused at the greeting, `Unsubmitted`, with no query sent; a peer
  that ends the connection after the query, or ends the exchange with no
  answer, `Unanswered`; a peer that answers twice, `Unanswered`, the Nexus
  leaving out that Nexus's threads at a List and answering a Send
  `Unobserved`, and going on at the next call.
- `tests/contract.rs`: the greeting of each socket, what each contract's
  digest covers, and the refusal of a peer on another contract.
- `tests/wire.rs`: the socket names, the Matrix file's name, and where the
  Capsule's and Codex's sockets are found.
- `tests/mint.rs` (feature `text`): the id, four characters of
  `[A-Za-z0-9]`, every character given, the letters of either case.
- `tests/datoms.rs` (feature `text`): the inputs and outputs of the Notion's
  "By hand", read and written as datoms, the Message a thread is handed, the
  Configuration, the emission, and how the translator carries the two calls.
- `tests/configuration.rs` (feature `text`): the tool that writes the first
  Matrix file, run from the Message package: the archive the Nexus reads, a
  file there refused and left, what is not a Configuration writing nothing.
- `tests/process.rs` (feature `text`): the package's pair started in a place
  of its own: no file, the sessions of a file read at the start, a file the
  tool wrote, a Configure kept for the next start, and a file of another
  format refusing the start. No Capsule or Codex Harness Nexus is in the
  place; the Nexus reports the one it cannot reach and goes on.

The emission is Mint alone: the Notion's `NameRead` is not built, as the
Capsule's List and the Codex Harness Nexus's List give each thread's name
typed.

## Running

```sh
nix build --no-link -L .#checks.x86_64-linux.default            # every test, with every feature
MESSAGE_NEXUS_PACKAGE=$(nix build --no-link --print-out-paths .#message) \
  cargo test --locked --all-features                             # by hand
```

The scenarios that run a process of the package need `MESSAGE_NEXUS_PACKAGE`,
its directory; the flake sets it for each check.
