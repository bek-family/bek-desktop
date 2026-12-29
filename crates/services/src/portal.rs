//! The desktop portal, as a program asks it: the person's own file dialog,
//! and an address opened in the program for it.

use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};
use zbus::{MatchRule, message};

use crate::{Result, ServiceError};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// What the dialog is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Files to open, one or as many as the person picks, of these types
    /// (MIME types, or endings: `.txt`); any, for none.
    Open { many: bool, types: Vec<String> },
    /// A place to save to, `name` the name suggested.
    Save { name: String },
}

type Options<'a> = HashMap<&'a str, Value<'a>>;

/// The dialog shown, and waited for: the files picked, none when the person
/// closed it. For a thread of its own: it takes as long as the person does.
///
/// # Errors
///
/// When the session has no portal.
pub fn pick(connection: &Connection, title: &str, dialog: &Dialog) -> Result<Vec<PathBuf>> {
    let token = format!("bek_{}", std::process::id());
    let mut options: Options<'_> = HashMap::from([("handle_token", Value::from(token.as_str()))]);
    let method = match dialog {
        Dialog::Open { many, types } => {
            options.insert("multiple", Value::from(*many));
            if !types.is_empty() {
                options.insert("filters", Value::from(vec![(title, patterns(types))]));
            }
            "OpenFile"
        }
        Dialog::Save { name } => {
            options.insert("current_name", Value::from(name.as_str()));
            "SaveFile"
        }
    };
    let answers = answers_for(connection, &token)?;
    connection.call_method(
        Some(PORTAL),
        PORTAL_PATH,
        Some(CHOOSER),
        method,
        &("", title, options),
    )?;
    let gone = || ServiceError::Answer("the portal went before the person picked".to_owned());
    let answer = answers.into_iter().next().ok_or_else(gone)??;
    let (code, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    Ok(if code == 0 { files_in(&results) } else { Vec::new() })
}

/// The answers to the request of that token, listened for before it is made.
fn answers_for(connection: &Connection, token: &str) -> Result<MessageIterator> {
    let own = connection.unique_name().map(|name| name.as_str().to_owned()).unwrap_or_default();
    let own = own.trim_start_matches(':').replace('.', "_");
    let path = format!("{PORTAL_PATH}/request/{own}/{token}");
    let rule = MatchRule::builder()
        .msg_type(message::Type::Signal)
        .interface(REQUEST)?
        .member("Response")?
        .path(path)?
        .build();
    Ok(MessageIterator::for_match_rule(rule, connection, None)?)
}

/// The types as the portal has them: 0 with a name's pattern, 1 with a MIME
/// type.
fn patterns(types: &[String]) -> Vec<(u32, String)> {
    let pattern = |kind: &String| match kind.strip_prefix('.') {
        Some(ending) => (0, format!("*.{ending}")),
        None => (1, kind.clone()),
    };
    types.iter().map(pattern).collect()
}

fn files_in(results: &HashMap<String, OwnedValue>) -> Vec<PathBuf> {
    let uris = results.get("uris").and_then(|uris| Vec::<String>::try_from(uris.clone()).ok());
    uris.unwrap_or_default().iter().filter_map(|uri| file_of(uri)).collect()
}

/// The file of a `file://` address.
fn file_of(uri: &str) -> Option<PathBuf> {
    let coded = uri.strip_prefix("file://")?.as_bytes();
    let (mut bytes, mut at) = (Vec::with_capacity(coded.len()), 0);
    while at < coded.len() {
        let two = (coded[at] == b'%').then(|| coded.get(at + 1..at + 3)).flatten();
        let byte = two.and_then(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok());
        bytes.push(byte.unwrap_or(coded[at]));
        at += if byte.is_some() { 3 } else { 1 };
    }
    Some(Path::new(std::ffi::OsStr::from_bytes(&bytes)).to_owned())
}

/// An address or a file opened in the program the person has for it, which
/// may come to the front with `token`.
///
/// # Errors
///
/// When there is no `xdg-open`.
pub fn open(what: &std::ffi::OsStr, token: Option<&str>) -> Result<()> {
    let mut command = std::process::Command::new("xdg-open");
    command.arg(what).stdin(std::process::Stdio::null());
    if let Some(token) = token {
        command.env("XDG_ACTIVATION_TOKEN", token);
    }
    let mut child = command.spawn()?;
    crate::aside("opening", move || _ = child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_patterns_of_names_or_kinds() {
        let types = [".txt".to_owned(), "image/*".to_owned()];
        assert_eq!(patterns(&types), [(0, "*.txt".to_owned()), (1, "image/*".to_owned())]);
    }

    #[test]
    fn a_files_address_is_its_path() {
        assert_eq!(file_of("file:///home/me/a%20b%CA%BB.txt"), Some("/home/me/a bʻ.txt".into()));
        assert_eq!(file_of("https://bek.uz"), None);
    }
}
