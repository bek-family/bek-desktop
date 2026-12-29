//! Leave to do what only an administrator may (PolicyKit): a program asks,
//! this session's agent puts it to the person, and their password goes to
//! the system's own helper, which alone checks it.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};

use async_channel::Sender;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedValue, Value};

use crate::object::Object;
use crate::{Result, ServiceError, aside};

const SERVICE: &str = "org.freedesktop.PolicyKit1";
const AGENT_PATH: &str = "/dev/bek/PolicyAgent";
const SOCKET: &str = "/run/polkit/agent-helper.socket";
const HELPER: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";

/// What is asked of the person.
#[derive(Clone, Debug)]
pub struct Request {
    /// What the program is to do, as the system says it.
    pub message: String,
    pub icon: String,
    /// Whose password it takes: the person's own, when they may.
    pub user: String,
    cookie: String,
    answer: Sender<bool>,
}

/// Something for who shows the question.
#[derive(Clone, Debug)]
pub enum News {
    Asked(Box<Request>),
    /// The program gave it up.
    GivenUp,
}

struct Agent {
    tell: Box<dyn Fn(News) + Send + Sync>,
}

type Identity = (String, HashMap<String, OwnedValue>);

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    /// Answered only once the person has: the program waits meanwhile.
    #[allow(clippy::too_many_arguments, unused_variables, reason = "the interface has them")]
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        icon_name: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<Identity>,
    ) -> zbus::fdo::Result<()> {
        let refused = || zbus::fdo::Error::AuthFailed("nobody may".to_owned());
        let user = chosen(&identities).ok_or_else(refused)?;
        let (answer, answered) = async_channel::bounded(1);
        let request = Request { message, icon: icon_name, user, cookie, answer };
        (self.tell)(News::Asked(Box::new(request)));
        match answered.recv().await {
            Ok(true) => Ok(()),
            _ => Err(zbus::fdo::Error::AuthFailed("the person said no".to_owned())),
        }
    }

    #[allow(unused_variables, reason = "the interface has it")]
    fn cancel_authentication(&self, cookie: &str) {
        (self.tell)(News::GivenUp);
    }
}

/// Whose password is asked for: this person's own if they may, else root's
/// or the first administrator's.
fn chosen(identities: &[Identity]) -> Option<String> {
    let own = rustix::process::getuid().as_raw();
    let users = identities.iter().filter(|(kind, _)| kind == "unix-user");
    let ids: Vec<u32> =
        users.filter_map(|(_, said)| said.get("uid")?.downcast_ref::<u32>().ok()).collect();
    let id = ids.iter().find(|id| **id == own).or(ids.first())?;
    let people = std::fs::read_to_string("/etc/passwd").ok()?;
    name_of(&people, *id)
}

fn name_of(people: &str, id: u32) -> Option<String> {
    let mut lines = people.lines().map(|line| line.split(':').collect::<Vec<_>>());
    let line = lines.find(|line| line.get(2).and_then(|own| own.parse().ok()) == Some(id))?;
    line.first().map(|name| (*name).to_owned())
}

/// This session's agent begun, on the system's bus; what is asked is given to
/// `tell`.
///
/// # Errors
///
/// When there is no PolicyKit, or the session has an agent already.
pub fn begin(
    system: &Connection,
    locale: &str,
    tell: impl Fn(News) + Send + Sync + 'static,
) -> Result<()> {
    system.object_server().at(AGENT_PATH, Agent { tell: Box::new(tell) })?;
    let interface = "org.freedesktop.PolicyKit1.Authority";
    let authority =
        Object::new(system, SERVICE, "/org/freedesktop/PolicyKit1/Authority", interface)?;
    let session = std::env::var("XDG_SESSION_ID")
        .map_err(|_| ServiceError::Answer("this is no session of logind's".to_owned()))?;
    let subject = ("unix-session", HashMap::from([("session-id", Value::from(session))]));
    authority.call("RegisterAuthenticationAgent", &(subject, locale, AGENT_PATH))
}

impl Request {
    /// `password` given to the system's helper, on a thread of its own;
    /// `done` is told whether it was right. If it was, the program has its
    /// leave.
    pub fn try_password(&self, password: String, done: impl FnOnce(bool) + Send + 'static) {
        let request = self.clone();
        aside("password", move || {
            let right = check(&request, password).unwrap_or_else(|error| {
                log::error!("the password cannot be checked: {error}");
                false
            });
            if right {
                _ = request.answer.send_blocking(true);
            }
            done(right);
        });
    }

    /// The person will not.
    pub fn refuse(&self) {
        _ = self.answer.send_blocking(false);
    }
}

/// Whether `password` is right: the helper asked, by its socket where systemd
/// has it, else begun.
fn check(request: &Request, password: String) -> std::io::Result<bool> {
    if Path::new(SOCKET).exists() {
        let mut line = UnixStream::connect(SOCKET)?;
        writeln!(line, "{}\n{}", request.user, request.cookie)?;
        let heard = line.try_clone()?;
        return talk(heard, line, password);
    }
    let mut command = Command::new(HELPER);
    command.arg(&request.user).stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut helper = command.spawn()?;
    let missing = || std::io::Error::from(std::io::ErrorKind::BrokenPipe);
    let mut says = helper.stdin.take().ok_or_else(missing)?;
    writeln!(says, "{}", request.cookie)?;
    let right = talk(helper.stdout.take().ok_or_else(missing)?, says, password);
    helper.wait()?;
    right
}

/// The helper's talk: it asks for the password, and says whether it was
/// right.
fn talk(heard: impl Read, mut says: impl Write, password: String) -> std::io::Result<bool> {
    let mut password = Some(password);
    for line in BufReader::new(heard).lines() {
        let line = line?;
        if line.starts_with("PAM_PROMPT_ECHO_OFF") {
            let Some(password) = password.take() else {
                return Ok(false);
            };
            says.write_all(format!("{password}\n").as_bytes())?;
            says.flush()?;
        } else if line.starts_with("PAM_PROMPT_ECHO_ON") {
            return Ok(false);
        } else if line == "SUCCESS" {
            return Ok(true);
        } else if line == "FAILURE" {
            return Ok(false);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_is_given_the_password_once_and_heard() {
        let mut said = Vec::new();
        let heard = b"PAM_TEXT_INFO Hi\nPAM_PROMPT_ECHO_OFF Password: \nSUCCESS\n";
        assert!(talk(&heard[..], &mut said, "sir".to_owned()).unwrap());
        assert_eq!(said, b"sir\n");
        let again = b"PAM_PROMPT_ECHO_OFF Password: \nPAM_PROMPT_ECHO_OFF Password: \n";
        assert!(!talk(&again[..], &mut Vec::new(), "sir".to_owned()).unwrap());
        assert!(!talk(&b"FAILURE\n"[..], &mut Vec::new(), String::new()).unwrap());
    }

    #[test]
    fn a_persons_name_is_found_by_their_number() {
        let people = "root:x:0:0:root:/root:/bin/bash\nali:x:1000:1000:Ali:/home/ali:/bin/bash\n";
        assert_eq!(name_of(people, 1000).as_deref(), Some("ali"));
        assert_eq!(name_of(people, 7), None);
    }
}
