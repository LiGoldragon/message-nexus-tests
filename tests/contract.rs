//! The Message Nexus's contracts, through the public surface of
//! `message-contract` and `message`: what each contract's digest covers, and
//! what each socket greets and refuses.

use message_contract::{meta, Answer, Call};
use signal::{ContractDigest, Contracted, Greeting, Handshake, HandshakeReceipt};

/// These values identify the 0.3 wire to outside clients: the public socket's
/// greeting and the meta socket's, each the digest of its `Input` composed
/// with that of its `Output`; and the greetings of the two peers the Nexus
/// calls, the Capsule's (Capsule Nexus 1.3.1) and the Codex Harness Nexus's
/// (1.3.0).
#[test]
fn both_sockets_greet_the_release_peer() {
    assert_eq!(
        <message::signal::Input as Greeting>::GREETING,
        ContractDigest(1_242_835_372_505_823_096)
    );
    assert_eq!(
        <meta::Input as Greeting>::GREETING,
        ContractDigest(7_477_808_729_481_109_457)
    );
    assert_eq!(
        <capsule::signal::Input as Greeting>::GREETING,
        ContractDigest(1_933_157_206_963_538_476)
    );
    assert_eq!(
        <codex::signal::Input as Greeting>::GREETING,
        ContractDigest(310_933_609_081_210_913)
    );
    // The greeting a peer is sent is the one the constant holds.
    assert_eq!(
        <message::signal::Input as Greeting>::greeting().contract_digest,
        <message::signal::Input as Greeting>::GREETING
    );
}

/// A greeting is the `Input`'s digest composed with the `Output`'s, so a
/// change in either moves it.
#[test]
fn a_greeting_is_the_inputs_digest_composed_with_the_outputs() {
    assert_eq!(
        <message::signal::Input as Greeting>::GREETING,
        Handshake::composed(
            <message::signal::Input as Contracted>::CONTRACT_DIGEST,
            &[<message::signal::Output as Contracted>::CONTRACT_DIGEST],
        ),
    );
    assert_eq!(
        <meta::Input as Greeting>::GREETING,
        Handshake::composed(
            <meta::Input as Contracted>::CONTRACT_DIGEST,
            &[<meta::Output as Contracted>::CONTRACT_DIGEST],
        ),
    );
}

/// The public `Input` covers what it names, which is the Loom's thread name
/// through `Sender` and `Receiver` and the message contract's own `Request`
/// (message 0.2.0, from signal-message-nexus), so a change in any of them
/// changes the greeting.
#[test]
fn the_public_input_covers_what_it_names() {
    assert_eq!(
        <message::signal::Input as Contracted>::CONTRACT_DIGEST,
        Handshake::composed(
            ContractDigest(-3_464_862_474_228_549_143),
            &[
                <message::signal::Sender as Contracted>::CONTRACT_DIGEST,
                <message::signal::Receiver as Contracted>::CONTRACT_DIGEST,
                <message::signal::Request as Contracted>::CONTRACT_DIGEST,
            ],
        ),
    );
    assert_eq!(
        <message::signal::Sender as Contracted>::CONTRACT_DIGEST,
        Handshake::composed(
            ContractDigest(7_232_025_749_819_050_046),
            &[<loom::ThreadName as Contracted>::CONTRACT_DIGEST],
        ),
    );
}

/// The public `Output` covers what it names: the request's id, the Loom's
/// thread name, `Receiver` and the Nexus's `Unobserved` (message 0.2.0, from
/// signal-message-nexus), so a change in any of them changes the greeting.
#[test]
fn the_public_output_covers_what_it_names() {
    assert_eq!(
        <message::signal::Output as Contracted>::CONTRACT_DIGEST,
        Handshake::composed(
            ContractDigest(3_262_193_978_729_562_088),
            &[
                <message::signal::RequestId as Contracted>::CONTRACT_DIGEST,
                <loom::ThreadName as Contracted>::CONTRACT_DIGEST,
                <message::signal::Receiver as Contracted>::CONTRACT_DIGEST,
                <nexus::Unobserved as Contracted>::CONTRACT_DIGEST,
            ],
        ),
    );
    assert_eq!(
        <message::signal::Output as Contracted>::CONTRACT_DIGEST,
        ContractDigest(-6_979_333_394_201_024_320)
    );
}

/// The meta `Input` covers the Capsule's `Session`, which it configures.
#[test]
fn the_meta_input_covers_the_capsules_session() {
    assert_eq!(
        <meta::Input as Contracted>::CONTRACT_DIGEST,
        Handshake::composed(
            ContractDigest(9_085_632_502_974_895_315),
            &[<capsule::signal::Session as Contracted>::CONTRACT_DIGEST],
        ),
    );
    assert_eq!(
        <meta::Output as Contracted>::CONTRACT_DIGEST,
        Handshake::composed(
            ContractDigest(-1_826_110_105_212_177_796),
            &[<capsule::signal::Session as Contracted>::CONTRACT_DIGEST],
        ),
    );
}

/// The Matrix bears a digest of its own, which the file does not carry.
#[test]
fn the_matrix_bears_its_own_digest() {
    assert_eq!(
        <message_contract::matrix::Configuration as Contracted>::CONTRACT_DIGEST,
        ContractDigest(-8_505_288_310_260_681_425)
    );
}

/// The socket carries the call the contract holds, and is greeted with the
/// signal's own greeting.
#[test]
fn the_call_the_public_socket_carries_bears_the_signals_greeting() {
    assert_eq!(
        <Call as Greeting>::GREETING,
        <message::signal::Input as Greeting>::GREETING
    );
    assert_eq!(
        Call(message::signal::Input::List).0,
        message::signal::Input::List
    );
    assert_eq!(
        Answer(message::signal::Output::Listed(vec![])).0,
        message::signal::Output::Listed(vec![])
    );
}

#[test]
fn a_peer_on_another_contract_is_refused_with_the_current_greeting() {
    let other = Handshake {
        contract_digest: ContractDigest(1),
    };
    let public = <message::signal::Input as Greeting>::GREETING;
    let meta_greeting = <meta::Input as Greeting>::GREETING;
    assert_eq!(
        <message::signal::Input as Greeting>::receipt(&other),
        HandshakeReceipt::ContractMismatch(public)
    );
    assert_eq!(
        <message::signal::Input as Greeting>::receipt(&<meta::Input as Greeting>::greeting()),
        HandshakeReceipt::ContractMismatch(public)
    );
    assert_eq!(
        <meta::Input as Greeting>::receipt(&<message::signal::Input as Greeting>::greeting()),
        HandshakeReceipt::ContractMismatch(meta_greeting)
    );
    assert_eq!(
        <meta::Input as Greeting>::receipt(&other),
        HandshakeReceipt::ContractMismatch(meta_greeting)
    );
}

#[test]
fn a_peer_on_the_same_contract_is_received() {
    let public = <message::signal::Input as Greeting>::GREETING;
    let meta_greeting = <meta::Input as Greeting>::GREETING;
    assert_eq!(
        <message::signal::Input as Greeting>::receipt(
            &<message::signal::Input as Greeting>::greeting()
        ),
        HandshakeReceipt::Greeted(public)
    );
    assert_eq!(
        <meta::Input as Greeting>::receipt(&<meta::Input as Greeting>::greeting()),
        HandshakeReceipt::Greeted(meta_greeting)
    );
}
