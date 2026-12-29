//! The person's contacts between the shell, which keeps them as JSON, and
//! the app, which has them as the phone's.

use apphost::{ContactRecord, Kin, Picture};
use serde::{Deserialize, Serialize};

/// A contact as it is kept: what is not said is empty.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    name: String,
    number: String,
    full_name: String,
    email: String,
    kin: String,
    favourite: bool,
    emergency: bool,
    ringtone: String,
    /// A PNG's or a JPEG's bytes, in hexadecimal.
    picture: Option<String>,
}

const KINS: [(Kin, &str); 5] = [
    (Kin::None, ""),
    (Kin::Family, "family"),
    (Kin::Friend, "friend"),
    (Kin::Classmate, "classmate"),
    (Kin::Teacher, "teacher"),
];

/// The contacts in the shell's `json`; none, when it is not understood.
pub fn read(json: &str) -> Vec<ContactRecord> {
    let kept: Vec<Kept> = serde_json::from_str(json).unwrap_or_default();
    kept.into_iter().map(contact).collect()
}

fn contact(kept: Kept) -> ContactRecord {
    let kin = KINS.iter().find(|(_, name)| *name == kept.kin).map_or(Kin::None, |(kin, _)| *kin);
    ContactRecord {
        name: kept.name,
        number: kept.number,
        full_name: kept.full_name,
        email: kept.email,
        kin,
        favourite: kept.favourite,
        emergency: kept.emergency,
        ringtone: kept.ringtone,
        picture: kept.picture.and_then(|hex| Picture::of(bytes_of(&hex)?)),
    }
}

/// `contact` as the shell keeps it.
pub fn written(contact: &ContactRecord) -> String {
    let kin = KINS.iter().find(|(kin, _)| *kin == contact.kin).map_or("", |(_, name)| *name);
    let kept = Kept {
        name: contact.name.clone(),
        number: contact.number.clone(),
        full_name: contact.full_name.clone(),
        email: contact.email.clone(),
        kin: kin.to_owned(),
        favourite: contact.favourite,
        emergency: contact.emergency,
        ringtone: contact.ringtone.clone(),
        picture: contact.picture.as_ref().map(|picture| hex_of(picture.data())),
    };
    serde_json::to_string(&kept).unwrap_or_default()
}

fn hex_of(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    let pairs = hex.as_bytes().chunks(2);
    pairs.map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_comes_back_from_the_shell_as_it_was() {
        let json = r#"[{"name": "Onam", "number": "+998901111111", "kin": "family"}]"#;
        let mut people = read(json);
        let mother = people.remove(0);
        assert_eq!((mother.kin, mother.favourite), (Kin::Family, false));
        assert_eq!(read(&format!("[{}]", written(&mother))), [mother]);
        assert!(read("nothing").is_empty());
    }

    #[test]
    fn bytes_are_letters_and_back() {
        assert_eq!(bytes_of(&hex_of(&[0, 15, 255])), Some(vec![0, 15, 255]));
        assert_eq!(bytes_of("0g"), None);
    }
}
