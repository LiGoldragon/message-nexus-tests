# Upgrades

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
