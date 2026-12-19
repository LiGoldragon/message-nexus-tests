//! The id a request is given, minted by the translator under `translating`:
//! four characters, each one of the letters and digits, the letters of either
//! case, so that two ids differing in a letter's case are two ids.

use message::signal::RequestId;
use message_contract::emission::{Emission, Mint, Minting_Data, Outcome};
use std::collections::HashSet;
use translator_contract::Emittable;

fn minted() -> String {
    match (Emission::Mint).emit().expect("an outcome") {
        Outcome::Minting(Minting_Data::Minted(RequestId(id))) => id,
        other => panic!("an id was minted: {other:?}"),
    }
}

#[test]
fn an_id_is_four_characters_of_letters_and_digits() {
    for _ in 0..2_000 {
        let id = minted();
        assert_eq!(id.chars().count(), 4, "{id}");
        assert!(
            id.chars()
                .all(|character| character.is_ascii_alphanumeric()),
            "{id}"
        );
    }
}

/// Every one of the sixty-two characters is given: the letters of both cases
/// and each digit, and none other.
#[test]
fn every_letter_of_either_case_and_every_digit_is_given() {
    let mut given = HashSet::new();
    for _ in 0..4_000 {
        given.extend(minted().chars());
    }
    let wanted: HashSet<char> = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
    assert_eq!(given, wanted);
}

#[test]
fn ids_are_not_one_id_and_are_of_both_cases() {
    let ids: HashSet<String> = (0..500).map(|_| minted()).collect();
    assert!(ids.len() > 490, "{}", ids.len());
    // The letters are case-sensitive: ids are made of both, and an id is not
    // the same as its lowercase.
    assert!(ids
        .iter()
        .any(|id| id.chars().any(|character| character.is_ascii_uppercase())));
    assert!(ids
        .iter()
        .any(|id| id.chars().any(|character| character.is_ascii_lowercase())));
    assert!(ids.iter().any(|id| *id != id.to_lowercase()));
}

#[test]
fn the_typed_mint_gives_an_id_too() {
    let Minting_Data::Minted(RequestId(id)) = (Mint {}).emit().expect("an outcome") else {
        panic!("an id was minted");
    };
    assert_eq!(id.chars().count(), 4);
    assert!(id
        .chars()
        .all(|character| character.is_ascii_alphanumeric()));
}
