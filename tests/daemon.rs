//! The Message Nexus's bodies, through the public surface of
//! `message-nexus-daemon`: the Nexus answering the public and the meta signal
//! over an emitter that answers from a script and a pair of calls to the
//! Capsule Nexus and the Codex Harness Nexus that answer from a script, each
//! keeping what it was asked. Each scenario keeps its Matrix file in a sandbox
//! of its own.

use capsule::signal::{Harness, Known, Pane, PaneId, Prompt_Data, Session};
use codex::signal::{Observed, Presence};
use harness::{Flow, SessionId, State, Tokens};
use loom::ThreadName;
use message::signal::{
    Answerable, Input, Letter, Message, Output, Receiver, Request, RequestId, Result_Data,
    Send_Data, Sender,
};
use message_contract::emission::{Emission, Minting_Data, Outcome};
use message_contract::matrix::Configuration;
use message_contract::meta;
use message_nexus::{
    Calling, CapsuleInput, CapsuleOutput, CodexInput, CodexOutput, Emitter, Messaging,
};
use message_nexus_tests::{spiritual, Sandbox};
use message_nexus_wire::matrix_file::MatrixFile;
use message_nexus_wire::ValidAdmission;
use nexus_serving::Unobserved;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Answer<Output> = Result<Output, Unobserved>;

/// What the Nexus is answered with by the Capsule, the Codex Harness Nexus and
/// its translator, and what it asked each. A Capsule that is asked to list a
/// Session that was not scripted is a mistake of the scenario.
struct Script {
    capsule_lists: Mutex<HashMap<String, Answer<CapsuleOutput>>>,
    prompt: Mutex<Answer<CapsuleOutput>>,
    codex_list: Mutex<Answer<CodexOutput>>,
    codex_send: Mutex<Answer<CodexOutput>>,
    mint: Mutex<Answer<Outcome>>,
    capsule_asked: Mutex<Vec<CapsuleInput>>,
    codex_asked: Mutex<Vec<CodexInput>>,
    emitted: Mutex<Vec<Emission>>,
}

impl Script {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            capsule_lists: Mutex::new(HashMap::new()),
            prompt: Mutex::new(Ok(CapsuleOutput::Prompted)),
            codex_list: Mutex::new(Ok(CodexOutput::Listed(Vec::new()))),
            codex_send: Mutex::new(Ok(CodexOutput::Sent)),
            mint: Mutex::new(Ok(minted("k7Ph"))),
            capsule_asked: Mutex::new(Vec::new()),
            codex_asked: Mutex::new(Vec::new()),
            emitted: Mutex::new(Vec::new()),
        })
    }

    fn capsule_lists(&self, session: &str, answer: Answer<CapsuleOutput>) {
        self.capsule_lists
            .lock()
            .unwrap()
            .insert(session.into(), answer);
    }

    fn listing(&self, session: &str, known: Vec<Known>) {
        self.capsule_lists(session, Ok(CapsuleOutput::Listed(known)));
    }

    fn codex_lists(&self, answer: Answer<CodexOutput>) {
        *self.codex_list.lock().unwrap() = answer;
    }

    fn sessions(&self, observed: Vec<Observed>) {
        self.codex_lists(Ok(CodexOutput::Listed(observed)));
    }

    fn prompted(&self, answer: Answer<CapsuleOutput>) {
        *self.prompt.lock().unwrap() = answer;
    }

    fn sent(&self, answer: Answer<CodexOutput>) {
        *self.codex_send.lock().unwrap() = answer;
    }

    fn mints(&self, answer: Answer<Outcome>) {
        *self.mint.lock().unwrap() = answer;
    }

    /// The Prompts the Capsule was asked for, with the Lists left out.
    fn prompts(&self) -> Vec<Prompt_Data> {
        self.capsule_asked
            .lock()
            .unwrap()
            .iter()
            .filter_map(|input| match input {
                CapsuleInput::Prompt(prompt) => Some(prompt.clone()),
                _ => None,
            })
            .collect()
    }

    /// The Sends the Codex Harness Nexus was asked for, with the Lists left
    /// out.
    fn sends(&self) -> Vec<codex::signal::Send_Data> {
        self.codex_asked
            .lock()
            .unwrap()
            .iter()
            .filter_map(|input| match input {
                CodexInput::Send(send) => Some(send.clone()),
                _ => None,
            })
            .collect()
    }

    /// The Sessions the Capsule was asked to list, in order.
    fn listed_sessions(&self) -> Vec<Session> {
        self.capsule_asked
            .lock()
            .unwrap()
            .iter()
            .filter_map(|input| match input {
                CapsuleInput::List(session) => Some(session.clone()),
                _ => None,
            })
            .collect()
    }

    fn codex_listed(&self) -> usize {
        self.codex_asked
            .lock()
            .unwrap()
            .iter()
            .filter(|input| matches!(input, CodexInput::List))
            .count()
    }

    fn emitted(&self) -> Vec<Emission> {
        self.emitted.lock().unwrap().clone()
    }
}

/// The script, handed to the Nexus as its emitter.
struct ScriptedEmitter(Arc<Script>);

impl Emitter for ScriptedEmitter {
    fn emit(&self, emission: Emission) -> Result<Outcome, Unobserved> {
        self.0.emitted.lock().unwrap().push(emission);
        self.0.mint.lock().unwrap().clone()
    }
}

/// The script, handed to the Nexus as what calls the Capsule and the Codex
/// Harness Nexus.
struct ScriptedCalls(Arc<Script>);

impl Calling for ScriptedCalls {
    fn capsule(&self, input: CapsuleInput) -> Result<CapsuleOutput, Unobserved> {
        self.0.capsule_asked.lock().unwrap().push(input.clone());
        match input {
            CapsuleInput::List(session) => self
                .0
                .capsule_lists
                .lock()
                .unwrap()
                .get(&session.0)
                .cloned()
                .unwrap_or_else(|| panic!("a List of the Session {} was scripted", session.0)),
            CapsuleInput::Prompt(_) => self.0.prompt.lock().unwrap().clone(),
            other => panic!("the Nexus asked the Capsule {other:?}"),
        }
    }

    fn codex(&self, input: CodexInput) -> Result<CodexOutput, Unobserved> {
        self.0.codex_asked.lock().unwrap().push(input.clone());
        match input {
            CodexInput::List => self.0.codex_list.lock().unwrap().clone(),
            CodexInput::Send(_) => self.0.codex_send.lock().unwrap().clone(),
            other => panic!("the Nexus asked the Codex Harness Nexus {other:?}"),
        }
    }
}

fn admission() -> ValidAdmission {
    ValidAdmission {
        deadline: Duration::from_secs(1),
        frame_capacity: 1 << 20,
        retry_delay: Duration::from_millis(5),
    }
}

fn minted(id: &str) -> Outcome {
    Outcome::Minting(Minting_Data::Minted(RequestId(id.into())))
}

fn session(name: &str) -> Session {
    Session(name.into())
}

fn pane(session_name: &str, pane_id: &str) -> Pane {
    Pane {
        session: session(session_name),
        pane_id: PaneId(pane_id.into()),
    }
}

fn known(pane: Pane, harness: Harness, name: Option<ThreadName>) -> Known {
    Known {
        pane,
        harness,
        thread_name_option: name,
        model_option: None,
    }
}

/// A pane running Claude, which has a thread name.
fn claude(session_name: &str, pane_id: &str, name: &str) -> Known {
    known(
        pane(session_name, pane_id),
        Harness::Claude,
        Some(spiritual(name)),
    )
}

fn observed(id: &str, name: &str, presence: Presence) -> Observed {
    Observed {
        session_id: SessionId(id.into()),
        thread_name: spiritual(name),
        model: capsule::signal::Model::Astra(capsule::signal::SextupleEffort::Medium),
        state: State::Flowing(Flow::Rested),
        tokens: Tokens(0),
        presence,
    }
}

fn up(id: &str, name: &str) -> Observed {
    observed(id, name, Presence::Up)
}

/// One scenario's Nexus over its script, its Matrix file in the scenario's
/// sandbox.
struct Fixture {
    nexus: Messaging<ScriptedEmitter, ScriptedCalls>,
    script: Arc<Script>,
    sandbox: Sandbox,
}

impl Fixture {
    /// A Nexus configured with the Herdr sessions named, as it is when its
    /// Matrix file holds them.
    fn new(label: &str, sessions: &[&str]) -> Self {
        let sandbox = Sandbox::new(label);
        let script = Script::new();
        let configuration = Configuration {
            session_vector: sessions.iter().map(|name| session(name)).collect(),
        };
        let nexus = Messaging::new(
            configuration,
            MatrixFile::in_state(sandbox.path()),
            ScriptedEmitter(Arc::clone(&script)),
            ScriptedCalls(Arc::clone(&script)),
            admission(),
        );
        Self {
            nexus,
            script,
            sandbox,
        }
    }

    fn list(&self) -> Output {
        Input::List.answer(&self.nexus)
    }

    fn names(&self) -> Vec<ThreadName> {
        match self.list() {
            Output::Listed(names) => names,
            other => panic!("a List was answered {other:?}"),
        }
    }

    fn send(&self, receiver: &str, request: Request) -> Output {
        Input::Send(Send_Data {
            sender: Sender(spiritual("Cosmology")),
            receiver: Receiver(spiritual(receiver)),
            request,
        })
        .answer(&self.nexus)
    }

    fn configure(&self, sessions: &[&str]) -> meta::Output {
        meta::Answerable::answer(
            &meta::Input::Configure(sessions.iter().map(|name| session(name)).collect()),
            &self.nexus,
        )
    }

    fn file(&self) -> MatrixFile {
        MatrixFile::in_state(self.sandbox.path())
    }
}

fn names(names: &[&str]) -> Vec<ThreadName> {
    names.iter().map(|name| spiritual(name)).collect()
}

fn question() -> Request {
    Request::Question("Which piece is next?".into())
}

fn letter(id: &str, text: &str) -> Letter {
    Letter {
        sender: Sender(spiritual("Cosmology")),
        request_id: RequestId(id.into()),
        string: text.into(),
    }
}

// List

#[test]
fn a_list_is_the_claude_panes_with_a_name_and_the_codex_sessions_up() {
    let fixture = Fixture::new("list-found", &["main"]);
    fixture.script.listing(
        "main",
        vec![
            claude("main", "1", "Loom"),
            // A pane of another harness, though it has a name.
            known(pane("main", "2"), Harness::Codex, Some(spiritual("Ethos"))),
            // A pane running Claude that has no thread name.
            known(pane("main", "3"), Harness::Claude, None),
            claude("main", "4", "Cosmology"),
        ],
    );
    fixture.script.sessions(vec![
        up("s1", "Capsule"),
        observed("s2", "Gathering", Presence::Down),
        up("s3", "Messenger"),
    ]);
    assert_eq!(
        fixture.names(),
        names(&["Loom", "Cosmology", "Capsule", "Messenger"])
    );
    // It asked the Capsule for the Session, and Codex for its sessions, and
    // made nothing: no id, no message.
    assert_eq!(fixture.script.listed_sessions(), vec![session("main")]);
    assert_eq!(fixture.script.codex_listed(), 1);
    assert!(fixture.script.prompts().is_empty() && fixture.script.sends().is_empty());
    assert!(fixture.script.emitted().is_empty());
}

#[test]
fn a_list_asks_the_capsule_for_each_session_configured() {
    let fixture = Fixture::new("list-sessions", &["main", "second", "third"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture.script.listing("second", vec![]);
    fixture.script.listing(
        "third",
        vec![
            claude("third", "1", "Ethos"),
            claude("third", "2", "Cosmology"),
        ],
    );
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    assert_eq!(
        fixture.names(),
        names(&["Loom", "Ethos", "Cosmology", "Capsule"])
    );
    assert_eq!(
        fixture.script.listed_sessions(),
        vec![session("main"), session("second"), session("third")]
    );
}

#[test]
fn a_list_holds_nothing_where_nothing_runs() {
    let fixture = Fixture::new("list-empty", &["main"]);
    fixture.script.listing("main", vec![]);
    fixture.script.sessions(vec![]);
    assert_eq!(fixture.list(), Output::Listed(vec![]));
}

/// What a Capsule gives that is not its Listed.
fn capsule_failures() -> Vec<Answer<CapsuleOutput>> {
    vec![
        Err(Unobserved::Unsubmitted),
        Err(Unobserved::Unanswered),
        Ok(CapsuleOutput::Unlisted(2)),
        Ok(CapsuleOutput::Unobserved(Unobserved::Unanswered)),
        Ok(CapsuleOutput::Closed),
    ]
}

#[test]
fn a_capsule_that_does_not_answer_or_refuses_leaves_out_only_its_own_threads() {
    for failure in capsule_failures() {
        let fixture = Fixture::new("list-capsule-failed", &["main", "second"]);
        fixture.script.capsule_lists("main", failure.clone());
        fixture
            .script
            .listing("second", vec![claude("second", "1", "Loom")]);
        fixture.script.sessions(vec![up("s1", "Capsule")]);
        // The Session that failed is left out alone: the other's panes and
        // Codex's sessions are listed.
        assert_eq!(fixture.names(), names(&["Loom", "Capsule"]), "{failure:?}");
        assert_eq!(fixture.script.listed_sessions().len(), 2);
    }
}

/// What the Codex Harness Nexus gives that is not its Listed.
fn codex_failures() -> Vec<Answer<CodexOutput>> {
    vec![
        Err(Unobserved::Unsubmitted),
        Err(Unobserved::Unanswered),
        Ok(CodexOutput::Refused(-32600)),
        Ok(CodexOutput::Unobserved(Unobserved::Unanswered)),
        Ok(CodexOutput::Down),
        Ok(CodexOutput::Stopped),
    ]
}

#[test]
fn a_codex_that_does_not_answer_or_refuses_leaves_out_only_its_own_threads() {
    for failure in codex_failures() {
        let fixture = Fixture::new("list-codex-failed", &["main"]);
        fixture
            .script
            .listing("main", vec![claude("main", "1", "Loom")]);
        fixture.script.codex_lists(failure.clone());
        assert_eq!(fixture.names(), names(&["Loom"]), "{failure:?}");
    }
}

#[test]
fn both_failing_leave_nothing_and_the_list_is_still_answered() {
    let fixture = Fixture::new("list-both-failed", &["main"]);
    fixture
        .script
        .capsule_lists("main", Err(Unobserved::Unanswered));
    fixture.script.codex_lists(Err(Unobserved::Unanswered));
    assert_eq!(fixture.list(), Output::Listed(vec![]));
}

#[test]
fn with_no_session_configured_the_capsule_is_not_asked_and_the_codex_threads_alone_are_listed() {
    let fixture = Fixture::new("list-no-session", &[]);
    fixture
        .script
        .sessions(vec![up("s1", "Capsule"), up("s2", "Messenger")]);
    assert_eq!(fixture.names(), names(&["Capsule", "Messenger"]));
    assert!(fixture.script.capsule_asked.lock().unwrap().is_empty());
}

// Send

#[test]
fn a_receiver_not_running_is_down_and_nothing_is_minted_or_sent() {
    let fixture = Fixture::new("send-down", &["main"]);
    fixture.script.listing(
        "main",
        vec![
            claude("main", "1", "Loom"),
            // The name of a pane of another harness, and of a Codex session
            // down, are not threads running now.
            known(pane("main", "2"), Harness::Codex, Some(spiritual("Ethos"))),
            known(pane("main", "3"), Harness::Claude, None),
        ],
    );
    fixture
        .script
        .sessions(vec![observed("s1", "Gathering", Presence::Down)]);
    for receiver in ["Ethos", "Gathering", "Nobody"] {
        for request in [
            question(),
            Request::Notice("The fix is landed.".into()),
            Request::Result(Result_Data {
                request_id: RequestId("k7Ph".into()),
                string: "The codec.".into(),
            }),
        ] {
            assert_eq!(
                fixture.send(receiver, request),
                Output::Down(Receiver(spiritual(receiver))),
                "{receiver}"
            );
        }
    }
    assert!(fixture.script.emitted().is_empty());
    assert!(fixture.script.prompts().is_empty() && fixture.script.sends().is_empty());
}

#[test]
fn a_claude_receiver_is_prompted_in_its_pane_and_the_send_is_sent_with_the_minted_id() {
    let fixture = Fixture::new("send-claude", &["main", "second"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture.script.listing(
        "second",
        vec![
            claude("second", "7", "Cosmology"),
            claude("second", "8", "Ethos"),
        ],
    );
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    assert_eq!(
        fixture.send("Ethos", question()),
        Output::Sent(RequestId("k7Ph".into()))
    );
    assert_eq!(
        fixture.script.prompts(),
        vec![Prompt_Data {
            pane: pane("second", "8"),
            message: Message::Question(letter("k7Ph", "Which piece is next?")),
        }]
    );
    assert!(fixture.script.sends().is_empty());
    assert_eq!(fixture.script.emitted(), vec![Emission::Mint]);
}

#[test]
fn a_codex_receiver_is_sent_to_in_its_session_and_the_send_is_sent_with_the_minted_id() {
    let fixture = Fixture::new("send-codex", &["main"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture
        .script
        .sessions(vec![up("s1", "Capsule"), up("s2", "Messenger")]);
    fixture.script.mints(Ok(minted("Zz09")));
    assert_eq!(
        fixture.send("Messenger", Request::Order("Post it.".into())),
        Output::Sent(RequestId("Zz09".into()))
    );
    assert_eq!(
        fixture.script.sends(),
        vec![codex::signal::Send_Data {
            session_id: SessionId("s2".into()),
            message: Message::Order(letter("Zz09", "Post it.")),
        }]
    );
    assert!(fixture.script.prompts().is_empty());
    assert_eq!(fixture.script.emitted(), vec![Emission::Mint]);
}

/// Each kind of request, its text, and the kind of Message it becomes: a
/// Letter of the sender, the id and the text.
fn kinds(id: &str) -> Vec<(Request, Message)> {
    vec![
        (Request::Order("a".into()), Message::Order(letter(id, "a"))),
        (
            Request::Question("b".into()),
            Message::Question(letter(id, "b")),
        ),
        (
            Request::Verbatim("c".into()),
            Message::Verbatim(letter(id, "c")),
        ),
        (
            Request::Paraphrased("d".into()),
            Message::Paraphrased(letter(id, "d")),
        ),
        (
            Request::Notice("e".into()),
            Message::Notice(letter(id, "e")),
        ),
    ]
}

#[test]
fn each_kind_of_request_reaches_the_receiver_as_its_message_kind() {
    for (request, message) in kinds("k7Ph") {
        let fixture = Fixture::new("send-kinds", &["main"]);
        fixture
            .script
            .listing("main", vec![claude("main", "1", "Loom")]);
        fixture.script.sessions(vec![up("s1", "Capsule")]);
        assert_eq!(
            fixture.send("Loom", request.clone()),
            Output::Sent(RequestId("k7Ph".into()))
        );
        assert_eq!(fixture.script.prompts()[0].message, message);
        assert_eq!(
            fixture.send("Capsule", request),
            Output::Sent(RequestId("k7Ph".into()))
        );
        assert_eq!(fixture.script.sends()[0].message, message);
        assert_eq!(
            fixture.script.emitted(),
            vec![Emission::Mint, Emission::Mint]
        );
    }
}

#[test]
fn a_result_carries_its_own_id_and_mints_nothing() {
    let fixture = Fixture::new("send-result", &["main"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    let result = || {
        Request::Result(Result_Data {
            request_id: RequestId("q3Xy".into()),
            string: "The codec.".into(),
        })
    };
    let message = Message::Result(letter("q3Xy", "The codec."));
    assert_eq!(
        fixture.send("Loom", result()),
        Output::Sent(RequestId("q3Xy".into()))
    );
    assert_eq!(fixture.script.prompts()[0].message, message);
    assert_eq!(
        fixture.send("Capsule", result()),
        Output::Sent(RequestId("q3Xy".into()))
    );
    assert_eq!(fixture.script.sends()[0].message, message);
    assert!(fixture.script.emitted().is_empty());
    // Not even where the translator would have refused it.
    fixture
        .script
        .mints(Ok(Outcome::Minting(Minting_Data::Unminted(5))));
    assert_eq!(
        fixture.send("Loom", result()),
        Output::Sent(RequestId("q3Xy".into()))
    );
    fixture.script.mints(Err(Unobserved::Unanswered));
    assert_eq!(
        fixture.send("Capsule", result()),
        Output::Sent(RequestId("q3Xy".into()))
    );
    assert!(fixture.script.emitted().is_empty());
}

#[test]
fn an_id_that_is_not_minted_is_refused_and_nothing_is_sent() {
    let fixture = Fixture::new("send-unminted", &["main"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    fixture
        .script
        .mints(Ok(Outcome::Minting(Minting_Data::Unminted(11))));
    assert_eq!(fixture.send("Loom", question()), Output::Refused(11));
    assert_eq!(fixture.send("Capsule", question()), Output::Refused(11));
    assert!(fixture.script.prompts().is_empty() && fixture.script.sends().is_empty());
    // A translator that gives no outcome leaves the Send unobserved, and
    // nothing is sent either.
    for unobserved in [Unobserved::Unsubmitted, Unobserved::Unanswered] {
        fixture.script.mints(Err(unobserved.clone()));
        assert_eq!(
            fixture.send("Loom", question()),
            Output::Unobserved(unobserved.clone())
        );
        assert_eq!(
            fixture.send("Capsule", question()),
            Output::Unobserved(unobserved)
        );
    }
    assert!(fixture.script.prompts().is_empty() && fixture.script.sends().is_empty());
}

#[test]
fn a_prompt_the_capsule_refuses_or_does_not_answer_is_refused_or_unobserved() {
    let fixture = Fixture::new("send-prompt-failed", &["main"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture.script.sessions(vec![]);
    for (answer, output) in [
        (Ok(CapsuleOutput::Unprompted(3)), Output::Refused(3)),
        (Ok(CapsuleOutput::Unprompted(-1)), Output::Refused(-1)),
        (
            Ok(CapsuleOutput::Unobserved(Unobserved::Unsubmitted)),
            Output::Unobserved(Unobserved::Unsubmitted),
        ),
        (
            Err(Unobserved::Unanswered),
            Output::Unobserved(Unobserved::Unanswered),
        ),
        (
            Err(Unobserved::Unsubmitted),
            Output::Unobserved(Unobserved::Unsubmitted),
        ),
        // An answer that is not the Prompt's is no outcome seen.
        (
            Ok(CapsuleOutput::Closed),
            Output::Unobserved(Unobserved::Unanswered),
        ),
    ] {
        fixture.script.prompted(answer.clone());
        assert_eq!(fixture.send("Loom", question()), output, "{answer:?}");
    }
}

#[test]
fn a_send_the_codex_refuses_is_refused_and_one_it_does_not_know_or_finds_down_is_down() {
    let fixture = Fixture::new("send-codex-failed", &[]);
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    let receiver = Receiver(spiritual("Capsule"));
    for (answer, output) in [
        (Ok(CodexOutput::Refused(-32600)), Output::Refused(-32600)),
        (Ok(CodexOutput::Refused(0)), Output::Refused(0)),
        (Ok(CodexOutput::Down), Output::Down(receiver.clone())),
        (Ok(CodexOutput::Unknown), Output::Down(receiver.clone())),
        (
            Ok(CodexOutput::Unobserved(Unobserved::Unanswered)),
            Output::Unobserved(Unobserved::Unanswered),
        ),
        (
            Err(Unobserved::Unsubmitted),
            Output::Unobserved(Unobserved::Unsubmitted),
        ),
        (
            Err(Unobserved::Unanswered),
            Output::Unobserved(Unobserved::Unanswered),
        ),
        // An answer that is not the Send's is no outcome seen.
        (
            Ok(CodexOutput::Stopped),
            Output::Unobserved(Unobserved::Unanswered),
        ),
    ] {
        fixture.script.sent(answer.clone());
        assert_eq!(fixture.send("Capsule", question()), output, "{answer:?}");
    }
}

#[test]
fn the_threads_running_are_found_afresh_by_each_send_and_none_is_kept() {
    let fixture = Fixture::new("send-afresh", &["main"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    assert_eq!(fixture.names(), names(&["Loom", "Capsule"]));
    assert!(matches!(
        fixture.send("Capsule", question()),
        Output::Sent(_)
    ));
    // The Codex session goes Down, the pane is gone: neither is remembered.
    fixture
        .script
        .sessions(vec![observed("s1", "Capsule", Presence::Down)]);
    fixture.script.listing("main", vec![]);
    for receiver in ["Capsule", "Loom"] {
        assert_eq!(
            fixture.send(receiver, question()),
            Output::Down(Receiver(spiritual(receiver)))
        );
    }
    assert_eq!(fixture.script.sends().len(), 1);
    assert!(fixture.script.prompts().is_empty());
    // Each Send asked both for what runs: one List and one Send before, one
    // List each of the two after.
    assert_eq!(fixture.script.codex_listed(), 4);
}

#[test]
fn a_thread_of_a_nexus_that_does_not_answer_is_down_and_the_other_nexus_is_still_sent_to() {
    let fixture = Fixture::new("send-one-nexus-down", &["main"]);
    fixture
        .script
        .capsule_lists("main", Err(Unobserved::Unanswered));
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    assert_eq!(
        fixture.send("Loom", question()),
        Output::Down(Receiver(spiritual("Loom")))
    );
    assert!(matches!(
        fixture.send("Capsule", question()),
        Output::Sent(_)
    ));
}

// Meta

#[test]
fn a_configure_replaces_the_sessions_and_writes_the_matrix_file() {
    let fixture = Fixture::new("configure", &["main"]);
    fixture
        .script
        .listing("main", vec![claude("main", "1", "Loom")]);
    fixture
        .script
        .listing("second", vec![claude("second", "1", "Ethos")]);
    fixture.script.listing("third", vec![]);
    fixture.script.sessions(vec![up("s1", "Capsule")]);
    assert_eq!(fixture.names(), names(&["Loom", "Capsule"]));
    assert_eq!(
        fixture.configure(&["second", "third"]),
        meta::Output::Configured(vec![session("second"), session("third")])
    );
    // What the file holds is what was configured, whole.
    assert_eq!(
        fixture.file().read().expect("the file"),
        Some(Configuration {
            session_vector: vec![session("second"), session("third")],
        })
    );
    // The sessions replace the first: main is asked no more.
    let before = fixture.script.listed_sessions().len();
    assert_eq!(fixture.names(), names(&["Ethos", "Capsule"]));
    assert_eq!(
        fixture.script.listed_sessions()[before..],
        [session("second"), session("third")]
    );
    // Nothing is left beside the file but the file.
    let entries: Vec<_> = std::fs::read_dir(fixture.sandbox.path())
        .expect("the sandbox")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(
        entries,
        vec![std::ffi::OsString::from(
            message_nexus_wire::MATRIX_FILE_NAME
        )]
    );
    // And again: the last Configure holds, and an empty one leaves no session.
    assert_eq!(fixture.configure(&[]), meta::Output::Configured(vec![]));
    assert_eq!(
        fixture.file().read().expect("the file"),
        Some(Configuration {
            session_vector: vec![]
        })
    );
    assert_eq!(fixture.names(), names(&["Capsule"]));
}

#[test]
fn a_nexus_that_started_with_no_file_holds_no_session_and_lists_the_codex_threads_alone() {
    let sandbox = Sandbox::new("no-file");
    let file = MatrixFile::in_state(sandbox.path());
    // As the Nexus starts: no file is no Herdr session.
    let configuration = file
        .read()
        .expect("no file is not a refusal")
        .unwrap_or(Configuration {
            session_vector: Vec::new(),
        });
    let script = Script::new();
    script.sessions(vec![up("s1", "Capsule")]);
    let nexus = Messaging::new(
        configuration,
        file,
        ScriptedEmitter(Arc::clone(&script)),
        ScriptedCalls(Arc::clone(&script)),
        admission(),
    );
    assert_eq!(
        Input::List.answer(&nexus),
        Output::Listed(names(&["Capsule"]))
    );
    assert!(script.capsule_asked.lock().unwrap().is_empty());
    // The first Configure writes the file that was not there.
    assert!(!sandbox
        .path()
        .join(message_nexus_wire::MATRIX_FILE_NAME)
        .exists());
    assert_eq!(
        meta::Answerable::answer(&meta::Input::Configure(vec![session("main")]), &nexus),
        meta::Output::Configured(vec![session("main")])
    );
    assert!(sandbox
        .path()
        .join(message_nexus_wire::MATRIX_FILE_NAME)
        .exists());
}

#[test]
fn a_matrix_that_cannot_be_written_is_reported_and_the_nexus_goes_on_with_the_new_sessions() {
    let sandbox = Sandbox::new("configure-unwritable");
    let script = Script::new();
    script.listing("second", vec![claude("second", "1", "Ethos")]);
    // The directory the file would be kept in is not there.
    let nexus = Messaging::new(
        Configuration {
            session_vector: vec![],
        },
        MatrixFile::in_state(&sandbox.path().join("absent")),
        ScriptedEmitter(Arc::clone(&script)),
        ScriptedCalls(Arc::clone(&script)),
        admission(),
    );
    assert_eq!(
        meta::Answerable::answer(&meta::Input::Configure(vec![session("second")]), &nexus),
        meta::Output::Configured(vec![session("second")])
    );
    assert_eq!(
        Input::List.answer(&nexus),
        Output::Listed(names(&["Ethos"]))
    );
    assert!(!sandbox.path().join("absent").exists());
}
