# Upgrades

## 0.2.1 — audit 98s8, findings 4 and 5

Tests of message-nexus 0.3.0, as 0.2.0; no pin moves and the greetings stay
(public `1242835372505823096`, meta `7477808729481109457`, the Capsule's
`1933157206963538476`, the Codex Harness Nexus's `310933609081210913`).

- **Finding 4.** `Pair::ended` (`tests/process.rs`) reaps the pair's leader
  whatever `killpg` answers: the wait is made after a `killpg` failure other
  than `ESRCH` too. A `killpg` failure and a wait failure are both told on
  standard error, together when both happen.
- **Finding 5.** `the_public_output_covers_what_it_names`
  (`tests/contract.rs`): the public `Output` composes `RequestId`, the Loom's
  `ThreadName`, `Receiver` and `nexus::Unobserved` (message 0.2.0, signal-message-nexus
  `865d0e4`), and its digest `-6979333394201024320` is pinned.
- **Counts.** 79 tests, 78 and 1 new.

## 0.2.0 — the tests of Message Nexus 0.3.0: the repin of 82n3, and the pair ended by `killpg`

Tests of message-nexus 0.3.0 (UPGRADES there): 78 tests, 75 and 3 new. The
message-nexus crates are taken at `51be975`, in place of `353ac02`.

| Greeting | 0.1.2 (Message Nexus 0.2.1) | tested now (0.3.0) |
|---|---|---|
| public socket (`message::signal::Input`) | `7413983324309847871` | `1242835372505823096` |
| meta socket | `-8843218506556817923` | `7477808729481109457` |
| the Capsule's public socket (1.3.1) | `3201765465725208255` | `1933157206963538476` |
| the Codex Harness Nexus's public socket (1.3.0) | `8241496181835172281` | `310933609081210913` |

- **The pins.** The spelling `https://www.github.com/LiGoldragon/message-nexus`
  is gone: the repository is named `https://github.com/LiGoldragon/message-nexus`.
  `message` 0.2.0 and `loom` 1.3.0 are taken from signal-message-nexus
  `865d0e4fa0cec37f70fd3cfc51a65133cce329dc`. The rest is on the pins of
  Message Nexus 0.3.0: capsule-nexus `f779ba5` (1.3.1), codex-harness-nexus
  `04885fe` (1.3.0), harness-nexus-library `66a018e` (1.1.0), signal `1ba7c85`
  (18.0.0), nexus `b066d9d` (0.18.0), translator-client, -contract and
  -serving together at `ff0629a`, the translator root at `6c878ba`.
  datom-codec `f95ddde` stays.
- **The rules.** `Contracted` bounds that mean the greeting are `Greeting`
  (`tests/lanes.rs`: the fake peer's `Query`, the receipts, the greetings);
  the per-file `DIGEST` constants are gone, so a greeting is read as
  `<X as Greeting>::GREETING` and a type's own digest as
  `<X as Contracted>::CONTRACT_DIGEST`. `tests/contract.rs` is rewritten on
  them: the four greetings above pinned, a greeting as the `Input`'s digest
  composed with the `Output`'s, what the public and meta `Input`s cover, the
  Matrix's own digest (`-8505288310260681425`), and the call the public socket
  carries bearing the signal's own greeting. The emission structs of the
  message contract keep their `…_Data` names at this Ethos Zero (they were
  checked by building), so no emission rename was made.
- **Audit yv3h (a).** A launched `Pair` is ended by one `killpg` of its
  process group (`nix` 0.30, the `signal` feature, under `text`), then the
  wait for its process, as translator's contract crate ends a group; a group
  already gone (`ESRCH`) is not a failure, any other is told on standard
  error and the scenario goes on. The `kill` program is no longer run.
- **Audit yv3h (b).** `a_dropped_pair_leaves_no_nexus_or_translator_process_behind`
  (`tests/process.rs`): with the pair's socket open, `/proc` shows
  `message-nexus` and `message-translator` in its group, and after the drop no
  process of the group is left running.
- **Audit yv3h (c).** Every comment names Message Nexus 0.3.0 alike (the
  Cargo.toml, the README, the flake's description, `proof/live-message.sh`'s
  header). The proof was not run again at this release.
- **The gate** is `fmt`, `clippy --all-targets --all-features -D warnings`
  and the flake's `checks.default`, which runs the scenarios against the
  package built from `51be975`.

## 0.1.2 — the lanes against a socket; the Matrix file's staging

Tests of message-nexus 0.2.1 (`353ac02`; UPGRADES there): 75 tests, 62 and 13 new.

| Greeting | tested |
|---|---|
| public socket | `7413983324309847871` (unchanged) |
| meta socket | `-8843218506556817923` (unchanged) |

- **`tests/lanes.rs`** (audit 2pvz, finding 3): the real `Lanes` against a
  fake peer on a Unix socket, built from the signal library's `Dispatch`,
  `Delivery`, `HandshakeReceipt` and framing. A peer on another digest is
  refused at the greeting and gives `Unsubmitted`, and is sent no query; a peer
  that ends the connection after the query, or ends the exchange without an
  answer, gives `Unanswered`; a peer that answers twice gives `Unanswered`
  (neither answer is taken), and the next call, a new connection, is answered.
  Over the Nexus: a Codex that answers a List twice leaves out its threads and
  the Capsule's are kept; a Send, or a Prompt, answered twice is
  `Unobserved.Unanswered`, and the next Send goes on.
- **`tests/matrix_file.rs`** (audit 2pvz, finding 2): nothing of the writer's is
  left beside the file, a file of another writer, or of an earlier version's
  `.next`, is untouched, a first Matrix is refused, `Present`, where a file is
  there, a first Matrix into a missing directory makes nothing, and eight
  creators, then eight writers, at once leave one file.
- **The pin.** The message-nexus crates, and the `github.com` patch of
  `message` and `loom`, are at `353ac02` (Message Nexus 0.2.1), by git; no
  path patch is left. Cargo.lock and Cargo.nix are regenerated. The process
  tests run with `MESSAGE_NEXUS_PACKAGE` set to the Message package built from
  that rev.

## 0.1.1 — the live proof

`proof/live-message.sh` proves the Message Nexus live on Prometheus: a test
herdr session of four random letters, the Capsule pair (`e2edf14`), the Codex
Harness pair (`8592cec`) on a private app-server and the Message pair, in one
place. It covers List of a Claude and a Codex thread, a Notice to Codex
answered by Luna, a multi-line Question reaching a Claude pane as one prompt,
Down for a name not running, and a Result keeping its own id. Run on 19 Dec
2026: all seven steps pass; transcript `/tmp/live-message-nndl.log` on
Prometheus. No test and no pin changed.

## 0.1.0 — the tests of Message Nexus 0.2.0, in a repository of their own

The tests of the Message Nexus (message-nexus 0.2.0, Notion message-nexus
0.1.0), which that repository leaves to a test repository of its own: no crate
of the Nexus keeps a surface for tests alone. 62 tests, on the branch
`notion-message`.

| Greeting | tested |
|---|---|
| public socket | `7413983324309847871` |
| meta socket | `-8843218506556817923` |

- The workspace is on the build base, as message-nexus is, and takes the
  message-nexus crates by git at `78a777c`, the 0.2.0 commit, and the shared
  libraries at the pins that repository uses: capsule-nexus `e2edf14`
  (the Capsule's contract), codex-harness-nexus `8592cec` (the Codex Harness
  Nexus's contract), harness-nexus-library `1baa0d9`, signal `f8483cd`, nexus
  `7708f8f`, translator `ec49803` and `1c5c8f1`, datom-codec `f95ddde`.
- The Capsule and the Codex Harness Nexus name `message` and `loom` by git rev
  `2192306` of message-nexus; a `[patch]` sends them to `78a777c`, so the
  types unify. The message-nexus crates are taken as
  `https://www.github.com/LiGoldragon/message-nexus` so that the patch names a
  URL other than the one it patches, which Cargo refuses.
- The Nexus's tests run over its public `Emitter` and `Calling`, each a script
  local to the test; the Nexus's own `Lanes` and `TranslatorLane`, which reach
  the sockets, are run in the process scenarios of the package.
- Each scenario on the filesystem holds a `Sandbox`, removed when it ends: the
  Matrix files, the places of the pair.
- The configuration tool's and the pair's tests run the package
  (`MESSAGE_NEXUS_PACKAGE`), as the flake sets it. A pair is started in a
  process group of its own, ended whole with the scenario.
- The Notion's emission has `NameRead`; the Nexus does not (Mint alone), so
  no test reads a label.
