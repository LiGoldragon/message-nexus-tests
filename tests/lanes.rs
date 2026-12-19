//! The Message Nexus's real `Lanes`, against a socket: each call is one
//! connection to a peer's public socket, greeted with the peer's
//! greeting, one query, and the answer read to the exchange's end. The peer is a
//! fake that listens on a Unix socket in the scenario's sandbox, and speaks
//! as a Nexus does (`nexus-serving`'s public connection): it reads the
//! greeting and answers its receipt, which ends the connection where it
//! refuses; it reads the query; it sends the deliveries it was given, in
//! order. Every frame is built and read with the signal library's own
//! framing and its `Dispatch`, `Delivery` and `HandshakeReceipt`, so the
//! peer holds no byte of its own.

use capsule::signal::{Harness, Known, Pane, PaneId, Session};
use codex::signal::{Observed, Presence};
use harness::{Flow, SessionId, State, Tokens};
use loom::ThreadName;
use message::signal::{
    Answerable, Input, Letter, Message, Output, Receiver, Request, RequestId, Send_Data, Sender,
};
use message_contract::emission::{Emission, Minting_Data, Outcome};
use message_contract::matrix::Configuration;
use message_nexus::{
    Calling, CapsuleInput, CapsuleOutput, CodexInput, CodexOutput, Emitter, Lanes, Messaging,
};
use message_nexus_tests::{spiritual, Sandbox};
use message_nexus_wire::matrix_file::MatrixFile;
use message_nexus_wire::ValidAdmission;
use nexus_serving::Unobserved;
use signal::{
    ByteViewable, Conclusion, Delivery, Dispatch, FrameCapacity, FrameError, FrameReading,
    FrameWriting, Greeting, HandshakeReceipt, Restorable, Signal, Signalizable,
};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

fn admission() -> ValidAdmission {
    ValidAdmission {
        deadline: Duration::from_secs(5),
        frame_capacity: 1 << 20,
        retry_delay: Duration::from_millis(5),
    }
}

/// What a fake peer does on one connection.
enum Behaviour<Response> {
    /// Answers the greeting with this receipt, which is its refusal where it
    /// is not `Greeted`, and then ends the connection without reading a
    /// query.
    Receipting(HandshakeReceipt),
    /// Settles the contract as its own, reads the query, sends these
    /// deliveries in order, and ends the connection.
    Serving(Vec<Delivery<Response>>),
}

/// What a fake peer found on one connection.
#[derive(Debug)]
struct Found<Query> {
    /// What the connection delivered to it, in order: the greeting, then the
    /// query where one came.
    received: Vec<Dispatch<Query>>,
    /// Whether the connection was ended by the caller, after the peer's
    /// receipt of the greeting, with nothing more sent.
    ended_by_the_caller: bool,
}

/// A fake peer: it listens at a socket, and serves one connection for each
/// behaviour it was given, in order.
struct Peer<Query> {
    serving: JoinHandle<Vec<Found<Query>>>,
}

impl<Query> Peer<Query>
where
    Query: Greeting + Send + 'static,
    Dispatch<Query>: rkyv::Archive,
    Signal<Dispatch<Query>>: Restorable<Dispatch<Query>>,
{
    fn at<Response>(socket: PathBuf, behaviours: Vec<Behaviour<Response>>) -> Self
    where
        Response: Send + 'static,
        Delivery<Response>: Signalizable,
    {
        let listener = UnixListener::bind(&socket).expect("the peer's socket");
        listener.set_nonblocking(true).expect("a polled listener");
        let serving = std::thread::spawn(move || {
            behaviours
                .into_iter()
                .map(|behaviour| Self::serve(&listener, behaviour))
                .collect()
        });
        Self { serving }
    }

    /// What the peer found on each connection once every behaviour has been
    /// served.
    fn found(self) -> Vec<Found<Query>> {
        self.serving.join().expect("the peer served each behaviour")
    }

    fn serve<Response>(listener: &UnixListener, behaviour: Behaviour<Response>) -> Found<Query>
    where
        Delivery<Response>: Signalizable,
    {
        let capacity = FrameCapacity::from(admission().frame_capacity);
        let mut stream = Self::accepted(listener);
        let mut received = Vec::new();
        let greeting = Self::dispatched(&mut stream, capacity)
            .expect("the caller greeted before anything else");
        let handshake = match &greeting {
            Dispatch::Greet(handshake) => handshake.clone(),
            other => panic!(
                "the first frame was not a greeting: {:?}",
                other_kind(other)
            ),
        };
        received.push(greeting);
        match behaviour {
            Behaviour::Receipting(receipt) => {
                Self::deliver(
                    &mut stream,
                    &Delivery::<Response>::Greeted(receipt),
                    capacity,
                );
                // A caller that was refused ends the connection and sends no
                // query: the next read finds it closed.
                let ended_by_the_caller = Self::dispatched(&mut stream, capacity).is_none();
                Found {
                    received,
                    ended_by_the_caller,
                }
            }
            Behaviour::Serving(deliveries) => {
                Self::deliver(
                    &mut stream,
                    &Delivery::<Response>::Greeted(Query::receipt(&handshake)),
                    capacity,
                );
                received.extend(Self::dispatched(&mut stream, capacity));
                for delivery in &deliveries {
                    Self::deliver(&mut stream, delivery, capacity);
                }
                Found {
                    received,
                    ended_by_the_caller: false,
                }
            }
        }
    }

    /// The next connection, waited for a bounded time.
    fn accepted(listener: &UnixListener) -> UnixStream {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).expect("a blocking stream");
                    stream
                        .set_read_timeout(Some(Duration::from_secs(10)))
                        .expect("a bounded read");
                    return stream;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < until, "no connection came to the peer");
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("the peer could not accept: {error}"),
            }
        }
    }

    /// The next frame as a `Dispatch`; `None` where the caller closed the
    /// connection between frames.
    fn dispatched(stream: &mut UnixStream, capacity: FrameCapacity) -> Option<Dispatch<Query>> {
        match stream.read_frame(capacity) {
            Ok(body) => Some(
                Signal::<Dispatch<Query>>::from(body.bytes().to_vec())
                    .restore()
                    .expect("a frame of the contract"),
            ),
            Err(FrameError::Io(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => None,
            Err(error) => panic!("the peer could not read a frame: {error}"),
        }
    }

    fn deliver<Response>(
        stream: &mut UnixStream,
        delivery: &Delivery<Response>,
        capacity: FrameCapacity,
    ) where
        Delivery<Response>: Signalizable,
    {
        stream
            .write_frame(&delivery.signalize().expect("archived"), capacity)
            .expect("the peer's frame written");
    }
}

fn other_kind<Query>(dispatch: &Dispatch<Query>) -> &'static str {
    match dispatch {
        Dispatch::Greet(_) => "a greeting",
        Dispatch::Query(_) => "a query",
    }
}

fn socket_in(sandbox: &Sandbox, name: &str) -> PathBuf {
    sandbox.path().join(name)
}

/// A socket where no peer listens.
fn nowhere(sandbox: &Sandbox, name: &str) -> PathBuf {
    sandbox.path().join(name)
}

fn lanes(capsule: &Path, codex: &Path) -> Lanes {
    Lanes::new(capsule.into(), codex.into(), admission())
}

fn session(name: &str) -> Session {
    Session(name.into())
}

fn list_of(name: &str) -> CapsuleInput {
    CapsuleInput::List(session(name))
}

fn claude(session_name: &str, pane_id: &str, name: &str) -> Known {
    Known {
        pane: Pane {
            session: session(session_name),
            pane_id: PaneId(pane_id.into()),
        },
        harness: Harness::Claude,
        thread_name_option: Some(spiritual(name)),
        model_option: None,
    }
}

fn up(id: &str, name: &str) -> Observed {
    Observed {
        session_id: SessionId(id.into()),
        thread_name: spiritual(name),
        model: capsule::signal::Model::Astra(capsule::signal::SextupleEffort::Medium),
        state: State::Flowing(Flow::Rested),
        tokens: Tokens(0),
        presence: Presence::Up,
    }
}

fn listed(known: Vec<Known>) -> CapsuleOutput {
    CapsuleOutput::Listed(known)
}

fn answer<Response>(response: Response) -> Delivery<Response> {
    Delivery::Answer(response)
}

fn end<Response>() -> Delivery<Response> {
    Delivery::End(Conclusion::Completed)
}

// The lanes alone

#[test]
fn a_peer_that_answers_once_is_read_to_its_end() {
    let sandbox = Sandbox::new("lanes-once");
    let socket = socket_in(&sandbox, "capsule.sock");
    let peer = Peer::<CapsuleInput>::at(
        socket.clone(),
        vec![Behaviour::Serving(vec![
            answer(listed(vec![claude("main", "1", "Loom")])),
            end(),
        ])],
    );
    let lanes = lanes(&socket, &nowhere(&sandbox, "codex.sock"));
    assert_eq!(
        lanes.capsule(list_of("main")),
        Ok(listed(vec![claude("main", "1", "Loom")]))
    );
    let found = peer.found();
    // The greeting is the Capsule's own, then the query as sent.
    assert_eq!(
        found[0].received,
        vec![
            Dispatch::Greet(<CapsuleInput as Greeting>::greeting()),
            Dispatch::Query(list_of("main"))
        ]
    );
}

#[test]
fn a_peer_on_another_digest_is_refused_at_the_greeting_and_nothing_is_submitted() {
    let sandbox = Sandbox::new("lanes-digest");
    // Each lane's peer holds the other's contract: it receipts the greeting
    // with its own greeting, as a Nexus built from another contract does.
    let other_of_capsule =
        <CodexInput as Greeting>::receipt(&<CapsuleInput as Greeting>::greeting());
    let other_of_codex = <CapsuleInput as Greeting>::receipt(&<CodexInput as Greeting>::greeting());
    assert_eq!(
        other_of_capsule,
        HandshakeReceipt::ContractMismatch(<CodexInput as Greeting>::GREETING)
    );
    assert_eq!(
        other_of_codex,
        HandshakeReceipt::ContractMismatch(<CapsuleInput as Greeting>::GREETING)
    );
    assert_ne!(
        <CapsuleInput as Greeting>::GREETING,
        <CodexInput as Greeting>::GREETING
    );

    let capsule = socket_in(&sandbox, "capsule.sock");
    let codex = socket_in(&sandbox, "codex.sock");
    let capsule_peer = Peer::<CapsuleInput>::at::<CapsuleOutput>(
        capsule.clone(),
        vec![Behaviour::Receipting(other_of_capsule)],
    );
    let codex_peer = Peer::<CodexInput>::at::<CodexOutput>(
        codex.clone(),
        vec![Behaviour::Receipting(other_of_codex)],
    );
    let lanes = lanes(&capsule, &codex);
    assert_eq!(lanes.capsule(list_of("main")), Err(Unobserved::Unsubmitted));
    assert_eq!(lanes.codex(CodexInput::List), Err(Unobserved::Unsubmitted));
    // Nothing was submitted: each peer was greeted, and was sent no query.
    let found = capsule_peer.found();
    assert_eq!(
        found[0].received,
        vec![Dispatch::Greet(<CapsuleInput as Greeting>::greeting())]
    );
    assert!(found[0].ended_by_the_caller);
    let found = codex_peer.found();
    assert_eq!(
        found[0].received,
        vec![Dispatch::Greet(<CodexInput as Greeting>::greeting())]
    );
    assert!(found[0].ended_by_the_caller);
}

#[test]
fn a_peer_that_ends_the_connection_after_the_query_is_unanswered() {
    let sandbox = Sandbox::new("lanes-closed");
    let capsule = socket_in(&sandbox, "capsule.sock");
    let codex = socket_in(&sandbox, "codex.sock");
    let capsule_peer = Peer::<CapsuleInput>::at::<CapsuleOutput>(
        capsule.clone(),
        vec![Behaviour::Serving(Vec::new())],
    );
    let codex_peer =
        Peer::<CodexInput>::at::<CodexOutput>(codex.clone(), vec![Behaviour::Serving(Vec::new())]);
    let lanes = lanes(&capsule, &codex);
    assert_eq!(lanes.capsule(list_of("main")), Err(Unobserved::Unanswered));
    assert_eq!(lanes.codex(CodexInput::List), Err(Unobserved::Unanswered));
    // The query was written whole: the peer read it, so the call may have
    // been made.
    assert_eq!(
        capsule_peer.found()[0].received,
        vec![
            Dispatch::Greet(<CapsuleInput as Greeting>::greeting()),
            Dispatch::Query(list_of("main"))
        ]
    );
    assert_eq!(
        codex_peer.found()[0].received,
        vec![
            Dispatch::Greet(<CodexInput as Greeting>::greeting()),
            Dispatch::Query(CodexInput::List)
        ]
    );
}

#[test]
fn a_peer_that_ends_the_exchange_with_no_answer_is_unanswered() {
    let sandbox = Sandbox::new("lanes-no-answer");
    let capsule = socket_in(&sandbox, "capsule.sock");
    let peer = Peer::<CapsuleInput>::at::<CapsuleOutput>(
        capsule.clone(),
        vec![
            Behaviour::Serving(vec![end()]),
            Behaviour::Serving(vec![Delivery::End(Conclusion::Faulted(
                signal::ExchangeFault::UnreadableQuery,
            ))]),
        ],
    );
    let lanes = lanes(&capsule, &nowhere(&sandbox, "codex.sock"));
    // Completed with nothing answered, and faulted: neither is an answer.
    assert_eq!(lanes.capsule(list_of("main")), Err(Unobserved::Unanswered));
    assert_eq!(lanes.capsule(list_of("main")), Err(Unobserved::Unanswered));
    assert_eq!(peer.found().len(), 2);
}

#[test]
fn a_socket_nobody_listens_at_is_unsubmitted() {
    let sandbox = Sandbox::new("lanes-absent");
    let lanes = lanes(
        &nowhere(&sandbox, "capsule.sock"),
        &nowhere(&sandbox, "codex.sock"),
    );
    assert_eq!(lanes.capsule(list_of("main")), Err(Unobserved::Unsubmitted));
    assert_eq!(lanes.codex(CodexInput::List), Err(Unobserved::Unsubmitted));
}

/// A peer that answers twice is `Unanswered`: the Lane reads each answer to
/// the end of the exchange and takes the call as answered only where there
/// was exactly one, so neither answer is taken for the call's. It is a new
/// connection each call, so what comes after is unaffected.
#[test]
fn a_peer_that_answers_twice_is_unanswered_and_the_next_call_is_answered() {
    let sandbox = Sandbox::new("lanes-twice");
    let capsule = socket_in(&sandbox, "capsule.sock");
    let first = listed(vec![claude("main", "1", "Loom")]);
    let second = listed(vec![claude("main", "2", "Cosmology")]);
    let peer = Peer::<CapsuleInput>::at(
        capsule.clone(),
        vec![
            Behaviour::Serving(vec![answer(first.clone()), answer(second.clone()), end()]),
            Behaviour::Serving(vec![answer(second.clone()), end()]),
        ],
    );
    let lanes = lanes(&capsule, &nowhere(&sandbox, "codex.sock"));
    assert_eq!(lanes.capsule(list_of("main")), Err(Unobserved::Unanswered));
    // Neither of the two answers is the call's, not the first and not the
    // last; a call after it is answered by what its own exchange says.
    assert_eq!(lanes.capsule(list_of("main")), Ok(second));
    let found = peer.found();
    // The query of the first call was written whole, so it may have been
    // made.
    assert_eq!(
        found[0].received,
        vec![
            Dispatch::Greet(<CapsuleInput as Greeting>::greeting()),
            Dispatch::Query(list_of("main"))
        ]
    );
    assert_eq!(found.len(), 2);
}

// The Nexus over the real lanes

/// The Nexus's minting is the translator's; here it gives one id.
struct Minting;

impl Emitter for Minting {
    fn emit(&self, _: Emission) -> Result<Outcome, Unobserved> {
        Ok(Outcome::Minting(Minting_Data::Minted(RequestId(
            "k7Ph".into(),
        ))))
    }
}

fn nexus(
    sandbox: &Sandbox,
    capsule: &Path,
    codex: &Path,
    sessions: &[&str],
) -> Messaging<Minting, Lanes> {
    Messaging::new(
        Configuration {
            session_vector: sessions.iter().map(|name| session(name)).collect(),
        },
        MatrixFile::in_state(sandbox.path()),
        Minting,
        lanes(capsule, codex),
        admission(),
    )
}

fn listed_names(nexus: &Messaging<Minting, Lanes>) -> Vec<ThreadName> {
    match Input::List.answer(nexus) {
        Output::Listed(names) => names,
        other => panic!("a List was answered {other:?}"),
    }
}

fn send(nexus: &Messaging<Minting, Lanes>, receiver: &str, text: &str) -> Output {
    Input::Send(Send_Data {
        sender: Sender(spiritual("Cosmology")),
        receiver: Receiver(spiritual(receiver)),
        request: Request::Question(text.into()),
    })
    .answer(nexus)
}

#[test]
fn a_codex_that_answers_a_list_twice_leaves_its_threads_out_and_the_nexus_goes_on() {
    let sandbox = Sandbox::new("nexus-list-twice");
    let capsule = socket_in(&sandbox, "capsule.sock");
    let codex = socket_in(&sandbox, "codex.sock");
    let capsule_listing = || listed(vec![claude("main", "1", "Loom")]);
    let capsule_peer = Peer::<CapsuleInput>::at(
        capsule.clone(),
        vec![
            Behaviour::Serving(vec![answer(capsule_listing()), end()]),
            Behaviour::Serving(vec![answer(capsule_listing()), end()]),
        ],
    );
    let codex_listing = || CodexOutput::Listed(vec![up("019b", "Cosmology")]);
    let codex_peer = Peer::<CodexInput>::at(
        codex.clone(),
        vec![
            // The first List is answered twice.
            Behaviour::Serving(vec![
                answer(codex_listing()),
                answer(codex_listing()),
                end(),
            ]),
            // The second is answered once.
            Behaviour::Serving(vec![answer(codex_listing()), end()]),
        ],
    );
    let nexus = nexus(&sandbox, &capsule, &codex, &["main"]);
    // Only the Codex's own threads are left out, and the Capsule's are kept.
    assert_eq!(listed_names(&nexus), vec![spiritual("Loom")]);
    // The next List is a new connection, and finds both.
    assert_eq!(
        listed_names(&nexus),
        vec![spiritual("Loom"), spiritual("Cosmology")]
    );
    assert_eq!(capsule_peer.found().len(), 2);
    assert_eq!(codex_peer.found().len(), 2);
}

#[test]
fn a_send_answered_twice_is_unobserved_and_the_next_send_goes_on() {
    let sandbox = Sandbox::new("nexus-send-twice");
    let capsule = socket_in(&sandbox, "capsule.sock");
    let codex = socket_in(&sandbox, "codex.sock");
    // Each Send finds the threads running first: the Capsule's List, then
    // the Codex's, then the Send to the Codex.
    let capsule_peer = Peer::<CapsuleInput>::at(
        capsule.clone(),
        vec![
            Behaviour::Serving(vec![answer(listed(Vec::new())), end()]),
            Behaviour::Serving(vec![answer(listed(Vec::new())), end()]),
        ],
    );
    let codex_listing = || CodexOutput::Listed(vec![up("019b", "Cosmology")]);
    let codex_peer = Peer::<CodexInput>::at(
        codex.clone(),
        vec![
            Behaviour::Serving(vec![answer(codex_listing()), end()]),
            Behaviour::Serving(vec![
                answer(CodexOutput::Sent),
                answer(CodexOutput::Sent),
                end(),
            ]),
            Behaviour::Serving(vec![answer(codex_listing()), end()]),
            Behaviour::Serving(vec![answer(CodexOutput::Sent), end()]),
        ],
    );
    let nexus = nexus(&sandbox, &capsule, &codex, &["main"]);
    // The Send was written whole and answered twice: it may have been made,
    // and the Nexus says so, as it does of a Send it got no answer to.
    assert_eq!(
        send(&nexus, "Cosmology", "Which piece is next?"),
        Output::Unobserved(Unobserved::Unanswered)
    );
    // The next Send is answered by what its own exchange says.
    assert_eq!(
        send(&nexus, "Cosmology", "Which piece is next?"),
        Output::Sent(RequestId("k7Ph".into()))
    );
    assert_eq!(capsule_peer.found().len(), 2);
    let found = codex_peer.found();
    // Both Sends reached the Codex as the same Message, to the same session.
    let message = Message::Question(Letter {
        sender: Sender(spiritual("Cosmology")),
        request_id: RequestId("k7Ph".into()),
        string: "Which piece is next?".into(),
    });
    let sent = CodexInput::Send(codex::signal::Send_Data {
        session_id: SessionId("019b".into()),
        message,
    });
    assert_eq!(found[1].received[1], Dispatch::Query(sent.clone()));
    assert_eq!(found[3].received[1], Dispatch::Query(sent));
}

#[test]
fn a_prompt_answered_twice_is_unobserved_and_the_next_send_goes_on() {
    let sandbox = Sandbox::new("nexus-prompt-twice");
    let capsule = socket_in(&sandbox, "capsule.sock");
    let codex = socket_in(&sandbox, "codex.sock");
    let listing = || listed(vec![claude("main", "1", "Loom")]);
    let capsule_peer = Peer::<CapsuleInput>::at(
        capsule.clone(),
        vec![
            Behaviour::Serving(vec![answer(listing()), end()]),
            Behaviour::Serving(vec![
                answer(CapsuleOutput::Prompted),
                answer(CapsuleOutput::Prompted),
                end(),
            ]),
            Behaviour::Serving(vec![answer(listing()), end()]),
            Behaviour::Serving(vec![answer(CapsuleOutput::Prompted), end()]),
        ],
    );
    let codex_peer = Peer::<CodexInput>::at(
        codex.clone(),
        vec![
            Behaviour::Serving(vec![answer(CodexOutput::Listed(Vec::new())), end()]),
            Behaviour::Serving(vec![answer(CodexOutput::Listed(Vec::new())), end()]),
        ],
    );
    let nexus = nexus(&sandbox, &capsule, &codex, &["main"]);
    assert_eq!(
        send(&nexus, "Loom", "Which piece is next?"),
        Output::Unobserved(Unobserved::Unanswered)
    );
    assert_eq!(
        send(&nexus, "Loom", "Which piece is next?"),
        Output::Sent(RequestId("k7Ph".into()))
    );
    assert_eq!(capsule_peer.found().len(), 4);
    assert_eq!(codex_peer.found().len(), 2);
}
