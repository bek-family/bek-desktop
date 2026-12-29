//! What `bek-run` is asked to do, read from its command line.

use std::path::{Path, PathBuf};

use bek_protocol::bus::Shared;

pub const USAGE: &str = "\
usage: bek-run <app> [--argument <text>] [--shared <json>] [--wake] [file or address]...

  <app>              an app's name (notes), or its package (./notes.wasm)
  --argument <text>  what it is opened with, as another app opens it
  --shared <json>    what another app shares with it
  --wake             woken as it asked to be, off the screen, unless it is open
  file or address    given to it, as shared with it";

/// What to open, and with what.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub app: String,
    pub argument: Option<String>,
    pub shared: Shared,
    pub wake: bool,
}

/// Reads the command line, the program's name left out; files are named from
/// `folder`.
///
/// # Errors
///
/// When it is not one `USAGE` describes; the error says what is wrong.
pub fn parse(arguments: &[String], folder: &Path) -> Result<Options, String> {
    let mut options = Options::default();
    let mut files = Vec::new();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        let mut value = || rest.next().cloned().ok_or(format!("{argument} needs a value"));
        match argument.as_str() {
            "--argument" => options.argument = Some(value()?),
            "--shared" => {
                let json = value()?;
                options.shared = serde_json::from_str(&json).map_err(|error| error.to_string())?;
            }
            "--wake" => options.wake = true,
            unknown if unknown.starts_with("--") => return Err(format!("{unknown}: no option")),
            app if options.app.is_empty() => app.clone_into(&mut options.app),
            file => files.push(file_of(file, folder)),
        }
    }
    if options.app.is_empty() {
        return Err("which app? name it".to_owned());
    }
    options.shared.files.extend(Shared::files(files).files);
    Ok(options)
}

/// A file as it is named on the command line: its path, or its address.
fn file_of(named: &str, folder: &Path) -> PathBuf {
    bek_surface::file_of(named).unwrap_or_else(|| folder.join(named))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Result<Options, String> {
        let arguments: Vec<String> = arguments.iter().map(|it| (*it).to_owned()).collect();
        parse(&arguments, Path::new("/home/me"))
    }

    #[test]
    fn an_app_is_opened_with_files_and_words() {
        let options = read(&["photos", "a.png", "file:///tmp/b%20c.png"]).unwrap();
        let files: Vec<_> = options
            .shared
            .files
            .iter()
            .map(|(path, name)| (path.as_path(), name.as_str()))
            .collect();
        assert_eq!(
            files,
            [(Path::new("/home/me/a.png"), "a.png"), (Path::new("/tmp/b c.png"), "b c.png")]
        );
        let options = read(&["notes", "--argument", "new", "--wake"]).unwrap();
        assert_eq!((options.argument.as_deref(), options.wake), (Some("new"), true));
    }

    #[test]
    fn what_is_not_understood_is_said() {
        assert!(read(&[]).is_err() && read(&["notes", "--argument"]).is_err());
        assert!(read(&["notes", "--loud"]).unwrap_err().contains("--loud"));
    }
}
