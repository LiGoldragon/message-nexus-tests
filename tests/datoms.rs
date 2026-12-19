//! The inputs and the outputs of the Notion's "By hand", read and written as
//! their datoms, through the public surface of `message`, `message-contract`
//! and the shared translator's text lane; and how the translator carries the
//! two calls to the Nexus.

use capsule::signal::Session;
use message::signal::{
    Input, Letter, Message, Output, Receiver, Request, RequestId, Result_Data, Send_Data, Sender,
};
use message_contract::emission::{Emission, Minting_Data, Outcome};
use message_contract::matrix::Configuration;
use message_contract::{meta, Answer, Call};
use message_nexus_tests::spiritual;
use shared_translator::{decode, encode, Caller, ProcessId, UserId};
use translator_contract::{Answered, Enveloping};
use translator_serving::{Budgeting, ValidTextBudget};

fn read<Value: datom_codec::Composing>(text: &str) -> Value {
    decode::<Value>(text, &mut ValidTextBudget::MAXIMUM.budget()).expect(text)
}

fn send(sender: &str, receiver: &str, request: Request) -> Input {
    Input::Send(Send_Data {
        sender: Sender(spiritual(sender)),
        receiver: Receiver(spiritual(receiver)),
        request,
    })
}

#[test]
fn the_inputs_of_the_notion_are_read() {
    assert_eq!(read::<Input>("List"), Input::List);
    assert_eq!(
        read::<Input>(
            "Send.{
              { Cosmology Spiritual.Higher }
              { Loom Spiritual.Higher }
              Question.«Which piece is next?» }"
        ),
        send(
            "Cosmology",
            "Loom",
            Request::Question("Which piece is next?".into())
        )
    );
    assert_eq!(
        read::<Input>(
            "Send.{
              { Loom Spiritual.Higher }
              { Cosmology Spiritual.Higher }
              Result.{ k7Ph «The codec.» } }"
        ),
        send(
            "Loom",
            "Cosmology",
            Request::Result(Result_Data {
                request_id: RequestId("k7Ph".into()),
                string: "The codec.".into(),
            })
        )
    );
    assert_eq!(
        read::<Input>(
            "Send.{
              { Loom Spiritual.Higher }
              { Ethos Spiritual.Higher }
              Notice.«The fix is landed.» }"
        ),
        send(
            "Loom",
            "Ethos",
            Request::Notice("The fix is landed.".into())
        )
    );
}

#[test]
fn every_kind_of_request_is_read_and_written_back() {
    for (text, request) in [
        ("Order.«a»", Request::Order("a".into())),
        ("Question.«b»", Request::Question("b".into())),
        ("Verbatim.«c»", Request::Verbatim("c".into())),
        ("Paraphrased.«d»", Request::Paraphrased("d".into())),
        ("Notice.«e»", Request::Notice("e".into())),
        (
            "Result.{ k7Ph «f» }",
            Request::Result(Result_Data {
                request_id: RequestId("k7Ph".into()),
                string: "f".into(),
            }),
        ),
    ] {
        assert_eq!(read::<Request>(text), request, "{text}");
        assert_eq!(read::<Request>(&encode(&request)), request, "{text}");
    }
}

#[test]
fn the_outputs_of_the_notion_are_written_and_read_back() {
    for (text, output) in [
        ("Sent.k7Ph", Output::Sent(RequestId("k7Ph".into()))),
        (
            "Down.{ Ethos Spiritual.Higher }",
            Output::Down(Receiver(spiritual("Ethos"))),
        ),
        ("Refused.-32600", Output::Refused(-32600)),
        (
            "Unobserved.Unanswered",
            Output::Unobserved(nexus::Unobserved::Unanswered),
        ),
        (
            "Unobserved.Unsubmitted",
            Output::Unobserved(nexus::Unobserved::Unsubmitted),
        ),
    ] {
        assert_eq!(read::<Output>(text), output, "{text}");
        // The encoder breaks a struct of two fields over lines where one is
        // not a plain word, which reads as the same.
        assert_eq!(read::<Output>(&encode(&output)), output, "{text}");
    }
    let listed = Output::Listed(vec![spiritual("Loom"), spiritual("Cosmology")]);
    assert_eq!(
        read::<Output>(
            "Listed.[
              { Loom Spiritual.Higher }
              { Cosmology Spiritual.Higher } ]"
        ),
        listed
    );
    assert_eq!(read::<Output>(&encode(&listed)), listed);
    assert_eq!(read::<Output>("Listed.[]"), Output::Listed(vec![]));
}

#[test]
fn the_message_a_thread_is_handed_is_read_as_the_notion_writes_it() {
    assert_eq!(
        read::<Message>(
            "Question.{
              { Cosmology Spiritual.Higher }
              k7Ph
              «Which piece is next?» }"
        ),
        Message::Question(Letter {
            sender: Sender(spiritual("Cosmology")),
            request_id: RequestId("k7Ph".into()),
            string: "Which piece is next?".into(),
        })
    );
    assert_eq!(
        read::<Message>(
            "Result.{
              { Loom Spiritual.Higher }
              k7Ph
              «The codec.» }"
        ),
        Message::Result(Letter {
            sender: Sender(spiritual("Loom")),
            request_id: RequestId("k7Ph".into()),
            string: "The codec.".into(),
        })
    );
}

#[test]
fn the_meta_inputs_and_outputs_of_the_notion_are_read_and_answered_as_they_were_asked() {
    let main = || vec![Session("main".into())];
    assert_eq!(
        read::<meta::Input>("Configure.[ main ]"),
        meta::Input::Configure(main())
    );
    assert_eq!(
        read::<meta::Output>("Configured.[ main ]"),
        meta::Output::Configured(main())
    );
    assert_eq!(
        encode(&meta::Output::Configured(main())),
        "Configured.[ main ]"
    );
    assert_eq!(
        read::<meta::Input>("Configure.[]"),
        meta::Input::Configure(vec![])
    );
    assert_eq!(
        read::<meta::Input>("Configure.[ main second ]"),
        meta::Input::Configure(vec![Session("main".into()), Session("second".into())])
    );
}

/// The Matrix as the configuration tool is given it.
#[test]
fn the_configuration_is_read_and_written_back() {
    let configuration = Configuration {
        session_vector: vec![Session("main".into()), Session("second".into())],
    };
    assert_eq!(read::<Configuration>("{ [ main second ] }"), configuration);
    assert_eq!(
        read::<Configuration>(&encode(&configuration)),
        configuration
    );
    assert_eq!(
        read::<Configuration>("{ [] }"),
        Configuration {
            session_vector: vec![]
        }
    );
}

/// The emission the Nexus makes: only a Mint, answered with the id or the
/// error number; no label is read.
#[test]
fn the_emission_and_its_outcomes_are_written_and_read_back() {
    assert_eq!(read::<Emission>("Mint"), Emission::Mint);
    assert_eq!(encode(&Emission::Mint), "Mint");
    for outcome in [
        Outcome::Minting(Minting_Data::Minted(RequestId("k7Ph".into()))),
        Outcome::Minting(Minting_Data::Unminted(5)),
    ] {
        assert_eq!(read::<Outcome>(&encode(&outcome)), outcome);
    }
    assert_eq!(
        read::<Minting_Data>("Minted.k7Ph"),
        Minting_Data::Minted(RequestId("k7Ph".into()))
    );
    assert_eq!(
        read::<Minting_Data>("Unminted.5"),
        Minting_Data::Unminted(5)
    );
}

#[test]
fn what_is_not_a_signal_is_not_read() {
    for text in [
        "Send",
        "List.x",
        "Send.{ { Loom Spiritual.Higher } Question.«x» }",
        "Send.{ { Loom Spiritual.Higher } { Ethos Spiritual.Higher } Tell.«x» }",
        "Send.{ { Loom Spiritual.Higher } { Ethos Spiritual.Higher } Result.«x» }",
        "Listed.[]",
    ] {
        assert!(
            decode::<Input>(text, &mut ValidTextBudget::MAXIMUM.budget()).is_err(),
            "{text}"
        );
    }
}

/// The translator carries each call to the Nexus as it was read, and what the
/// Nexus answers as it was answered: nothing is wrapped but the type that makes
/// the public signal the contract's own.
#[test]
fn the_translator_carries_the_calls_as_they_were_read() {
    let caller = || Caller {
        process_id: ProcessId(1),
        user_id: UserId(2),
    };
    let input = send("Cosmology", "Loom", Request::Order("Go.".into()));
    assert_eq!(Call::enveloped(caller(), input.clone()), Call(input));
    let output = Output::Sent(RequestId("k7Ph".into()));
    assert_eq!(Answer::answered(Answer(output.clone())).ok(), Some(output));
    let configure = meta::Input::Configure(vec![Session("main".into())]);
    assert_eq!(
        meta::Input::enveloped(caller(), configure.clone()),
        configure
    );
    let configured = meta::Output::Configured(vec![Session("main".into())]);
    assert_eq!(
        meta::Output::answered(configured.clone()).ok(),
        Some(configured)
    );
}
