//! The person's contacts, which every Bek app that needs them shares: kept
//! here as the JSON they are given as, by their numbers.

use std::path::PathBuf;

use bek_protocol::folders;
use serde_json::{Map, Value};

/// The contacts there are.
#[derive(Default)]
pub struct Contacts(Vec<Map<String, Value>>);

impl Contacts {
    fn path() -> PathBuf {
        folders::data().join("contacts.json")
    }

    #[must_use]
    pub fn read() -> Self {
        Self(bek_protocol::read(&Self::path()))
    }

    pub fn keep(&self) {
        if let Err(error) = bek_protocol::write(&Self::path(), &self.0) {
            log::error!("the contacts are not kept: {error}");
        }
    }

    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    /// A contact put in the place of the one with its number; whether it is
    /// one.
    pub fn put(&mut self, json: &str) -> bool {
        let Ok(contact) = serde_json::from_str::<Map<String, Value>>(json) else {
            return false;
        };
        let Some(number) = number_of(&contact).map(str::to_owned) else {
            return false;
        };
        self.remove(&number);
        self.0.push(contact);
        let name = |of: &Map<String, Value>| {
            of.get("name").and_then(Value::as_str).unwrap_or_default().to_lowercase()
        };
        self.0.sort_by_key(name);
        true
    }

    pub fn remove(&mut self, number: &str) {
        self.0.retain(|contact| number_of(contact) != Some(number));
    }
}

fn number_of(contact: &Map<String, Value>) -> Option<&str> {
    contact.get("number")?.as_str().filter(|number| !number.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_takes_the_place_of_the_one_with_its_number() {
        let mut contacts = Contacts::default();
        assert!(contacts.put(r#"{"name": "Vali", "number": "2"}"#));
        assert!(contacts.put(r#"{"name": "Ali", "number": "1", "kin": "friend"}"#));
        assert!(contacts.put(r#"{"name": "Zafar", "number": "2"}"#));
        assert!(!contacts.put(r#"{"name": "Hech kim"}"#));
        let names =
            |of: &Contacts| of.0.iter().map(|it| it["name"].to_string()).collect::<Vec<_>>();
        assert_eq!(names(&contacts), ["\"Ali\"", "\"Zafar\""]);
        contacts.remove("1");
        assert_eq!(names(&contacts), ["\"Zafar\""]);
    }
}
