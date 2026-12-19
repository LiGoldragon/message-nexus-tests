//! The Message Nexus's contracts, through the public surface of
//! `message-contract` and `message`: what each contract's digest covers, and
//! what each socket greets and refuses.

use message_contract::{meta, Answer, Call};
use signal::{ContractDigest, Contracted, Handshake, HandshakeReceipt};

/// These two values identify the 0.2 wire to outside clients: the public
/// socket's greeting and the meta socket's, each the digest of its contract
/// and of the contracts it imports.
#[test]
fn both_sockets_greet_the_release_peer() {
    assert_eq!(
        message::signal::Input::greeting().contract_digest,
        ContractDigest(7_413_983_324_309_847_871)
    );
    assert_eq!(
        meta::Input::greeting().contract_digest,
        ContractDigest(-8_843_218_506_556_817_923)
    );
}

/// The public contract covers what it imports, so a change in the Loom or the
/// nexus library changes the greeting.
#[test]
fn the_public_contract_covers_what_it_imports() {
    assert_eq!(
        message::signal::DIGEST,
        Handshake::composed(
            ContractDigest(1_439_532_845_303_967_428),
            &[nexus::DIGEST, loom::DIGEST],
        ),
    );
}

/// The meta contract covers the Capsule's, whose Session it configures.
#[test]
fn the_meta_contract_covers_the_capsules() {
    assert_eq!(
        meta::DIGEST,
        Handshake::composed(
            ContractDigest(329_558_246_204_051_616),
            &[capsule::signal::DIGEST],
        ),
    );
}

/// The socket carries the call the contract holds, and is greeted with the
/// signal's own digest.
#[test]
fn the_call_the_public_socket_carries_bears_the_signals_digest() {
    assert_eq!(Call::CONTRACT_DIGEST, message::signal::DIGEST);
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
fn a_peer_on_another_contract_is_refused_with_the_current_digest() {
    let other = Handshake {
        contract_digest: ContractDigest(1),
    };
    assert_eq!(
        message::signal::Input::receipt(&other),
        HandshakeReceipt::ContractMismatch(message::signal::DIGEST)
    );
    assert_eq!(
        message::signal::Input::receipt(&meta::Input::greeting()),
        HandshakeReceipt::ContractMismatch(message::signal::DIGEST)
    );
    assert_eq!(
        meta::Input::receipt(&message::signal::Input::greeting()),
        HandshakeReceipt::ContractMismatch(meta::DIGEST)
    );
    assert_eq!(
        meta::Input::receipt(&other),
        HandshakeReceipt::ContractMismatch(meta::DIGEST)
    );
}

#[test]
fn a_peer_on_the_same_contract_is_received() {
    assert_eq!(
        message::signal::Input::receipt(&message::signal::Input::greeting()),
        HandshakeReceipt::Greeted(message::signal::DIGEST)
    );
    assert_eq!(
        meta::Input::receipt(&meta::Input::greeting()),
        HandshakeReceipt::Greeted(meta::DIGEST)
    );
}
