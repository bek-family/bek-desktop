//! A password checked by the system (PAM), as the login checks it, in a
//! process of its own.

use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write as _};
use std::process::{Command, ExitCode, Stdio};

use nonstick::{
    AuthnFlags, ConversationAdapter, Result as PamResult, Transaction as _, TransactionBuilder,
};
use zeroize::Zeroizing;

/// The rules a password is checked by: `/usr/lib/pam.d/bek-lock`.
const SERVICE: &str = "bek-lock";

/// Whoever PAM asks: it is told the password, and nothing else.
struct Answers(Zeroizing<String>);

impl ConversationAdapter for Answers {
    fn prompt(&self, _: impl AsRef<OsStr>) -> PamResult<OsString> {
        Err(nonstick::ErrorCode::ConversationError)
    }

    fn masked_prompt(&self, _: impl AsRef<OsStr>) -> PamResult<OsString> {
        Ok(OsString::from(self.0.as_str()))
    }

    fn error_msg(&self, message: impl AsRef<OsStr>) {
        log::warn!("PAM: {}", message.as_ref().to_string_lossy());
    }

    fn info_msg(&self, message: impl AsRef<OsStr>) {
        log::info!("PAM: {}", message.as_ref().to_string_lossy());
    }
}

/// The process that checks: a password on its input, and whether it is right
/// as it ends.
pub fn run() -> ExitCode {
    let mut password = Zeroizing::new(String::with_capacity(512));
    let read = std::io::stdin().take(512).read_to_string(&mut password);
    let right = match (read, bek_services::person::name()) {
        (Ok(_), Some(user)) => is_right(&user, password).map_err(|error| error.to_string()),
        _ => Err("whose password it is is not known".to_owned()),
    };
    match right {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            log::info!("not right: {why}");
            ExitCode::FAILURE
        }
    }
}

fn is_right(user: &str, password: Zeroizing<String>) -> PamResult<()> {
    let answers = Answers(password).into_conversation();
    let mut asked = TransactionBuilder::new_with_service(SERVICE).username(user).build(answers)?;
    asked.authenticate(AuthnFlags::empty())?;
    asked.account_management(AuthnFlags::empty())
}

/// Whether `password` is the person's: asked of a process of its own, and
/// waited for. Of what cannot be asked, no.
pub fn ask(password: &Zeroizing<String>) -> bool {
    let asked = || {
        let mut command = Command::new(std::env::current_exe()?);
        let mut child = command.arg("--check").stdin(Stdio::piped()).spawn()?;
        if let Some(mut to) = child.stdin.take() {
            to.write_all(password.as_bytes())?;
        }
        child.wait()
    };
    let ended: std::io::Result<_> = asked();
    ended
        .map_err(|error| log::error!("no password can be checked: {error}"))
        .is_ok_and(|it| it.success())
}
