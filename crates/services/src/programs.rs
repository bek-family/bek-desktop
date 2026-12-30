//! The programs there are, by their `.desktop` files, Bek's apps among them:
//! what each is called in the person's language, what it opens, and how it
//! is begun: in a scope of its own, so that it outlives who began it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs};

use bek_protocol::folders;

use crate::{Result, aside};

/// Something else a program does, from its menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Action {
    pub title: String,
    pub exec: String,
}

/// A program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    /// Its file's name without its ending: `org.gnome.Nautilus`.
    pub id: String,
    pub file: PathBuf,
    /// Its title in the person's language, and in every other it has: what
    /// it is looked for by.
    pub title: String,
    pub names: Vec<String>,
    pub about: String,
    pub icon: String,
    pub exec: String,
    pub terminal: bool,
    /// The class its windows have, when that is not its name.
    pub class: String,
    pub types: Vec<String>,
    pub actions: Vec<Action>,
    /// A terminal: what is pressed in it is letters, `Ctrl+V` too.
    pub emulator: bool,
    /// Not shown among the programs, though it opens files.
    pub hidden: bool,
}

type Group = BTreeMap<String, String>;

/// Every program, by title; the person's own file before the system's of the
/// same name.
#[must_use]
pub fn all(language: &str) -> Vec<Program> {
    let mut found: BTreeMap<String, Program> = BTreeMap::new();
    for folder in folders::shares().iter().map(|share| share.join("applications")) {
        for (id, file) in files_in(&folder, "") {
            if found.contains_key(&id) {
                continue;
            }
            let read = fs::read_to_string(&file).ok().map(|text| read(&text, language));
            if let Some(program) = read {
                let gone = Program { hidden: true, ..Program::default() };
                found.insert(id.clone(), Program { id, file, ..program.unwrap_or(gone) });
            }
        }
    }
    let mut programs: Vec<Program> =
        found.into_values().filter(|it| !it.title.is_empty()).collect();
    programs.sort_by_key(|program| program.title.to_lowercase());
    programs
}

/// The `.desktop` files in `folder` and the folders in it, whose names are
/// then before theirs: `kde/a.desktop` is `kde-a`.
fn files_in(folder: &Path, before: &str) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if path.is_dir() {
            found.extend(files_in(&path, &format!("{before}{name}-")));
        } else if let Some(id) = name.strip_suffix(".desktop") {
            found.push((format!("{before}{id}"), path));
        }
    }
    found
}

/// A `.desktop` file read; none for one that says it is not there for us.
#[must_use]
pub fn read(text: &str, language: &str) -> Option<Program> {
    let groups = groups_of(text);
    let entry = groups.get("Desktop Entry")?;
    let get = |key: &str| entry.get(key).cloned().unwrap_or_default();
    let is = |key: &str| get(key) == "true";
    if get("Type") != "Application" || is("Hidden") || !is_ours(entry) || !is_there(&get("TryExec"))
    {
        return None;
    }
    let names = entry.iter().filter(|(key, _)| {
        ["Name", "GenericName", "Keywords"].contains(&key.split('[').next().unwrap_or_default())
    });
    let actions = list(&get("Actions")).into_iter().filter_map(|name| {
        let own = groups.get(&format!("Desktop Action {name}"))?;
        Some(Action { title: said_in(own, "Name", language), exec: own.get("Exec")?.clone() })
    });
    Some(Program {
        title: said_in(entry, "Name", language),
        about: said_in(entry, "Comment", language),
        names: names.map(|(_, name)| name.to_lowercase()).collect(),
        icon: get("Icon"),
        exec: get("Exec"),
        terminal: is("Terminal"),
        class: get("StartupWMClass"),
        types: list(&get("MimeType")),
        actions: actions.collect(),
        emulator: list(&get("Categories")).iter().any(|own| own == "TerminalEmulator"),
        hidden: is("NoDisplay"),
        ..Program::default()
    })
}

fn groups_of(text: &str) -> BTreeMap<String, Group> {
    let (mut groups, mut name) = (BTreeMap::<String, Group>::new(), String::new());
    for line in text.lines().map(str::trim).filter(|line| !line.starts_with('#')) {
        if let Some(own) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            own.clone_into(&mut name);
        } else if let Some((key, value)) = line.split_once('=') {
            let value = unescaped(value.trim());
            groups.entry(name.clone()).or_default().insert(key.trim().to_owned(), value);
        }
    }
    groups
}

fn unescaped(value: &str) -> String {
    value.replace("\\s", " ").replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")
}

fn list(value: &str) -> Vec<String> {
    value.split(';').map(str::trim).filter(|item| !item.is_empty()).map(str::to_owned).collect()
}

/// What `key` says in `language`, else in the file's own.
fn said_in(group: &Group, key: &str, language: &str) -> String {
    let own = group.get(&format!("{key}[{language}]")).or_else(|| group.get(key));
    own.cloned().unwrap_or_default()
}

/// Whether the program is for this desktop: for the first it names itself.
/// The names after are there for programs that ask what they run in, and
/// GNOME's own settings say nothing here.
fn is_ours(entry: &Group) -> bool {
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Bek".to_owned());
    let own = desktops.split(':').next().unwrap_or_default();
    let named = |key: &str| entry.get(key).map(|names| list(names).iter().any(|name| name == own));
    named("OnlyShowIn").unwrap_or(true) && !named("NotShowIn").unwrap_or(false)
}

/// Whether the program `name` is on the path; nothing named is.
#[must_use]
pub fn is_there(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') {
        return name.is_empty() || Path::new(name).exists();
    }
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path).any(|folder| folder.join(name).exists())
}

/// A command as it is run: `exec` with `files` in the place of its fields.
#[must_use]
pub fn command(program: &Program, exec: &str, files: &[OsString]) -> Vec<OsString> {
    let mut words: Vec<OsString> = Vec::new();
    let mut given = false;
    for word in split(exec) {
        match word.as_str() {
            "%f" | "%u" => words.extend(files.first().cloned()),
            "%F" | "%U" => words.extend(files.iter().cloned()),
            "%i" if !program.icon.is_empty() => {
                words.extend(["--icon".into(), program.icon.clone().into()]);
            }
            "%c" => words.push(program.title.clone().into()),
            "%k" => words.push(program.file.clone().into()),
            "%i" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
            _ => words.push(word.replace("%%", "%").into()),
        }
        given |= matches!(word.as_str(), "%f" | "%u" | "%F" | "%U");
    }
    if !given {
        words.extend(files.iter().cloned());
    }
    if program.terminal {
        words.splice(0..0, ["xdg-terminal-exec".into()]);
    }
    words
}

/// A command's words: those in quotes one each, what `\` is before as it is.
fn split(exec: &str) -> Vec<String> {
    let (mut words, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    let mut letters = exec.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => (quoted, any) = (!quoted, true),
            '\\' if quoted => word.extend(letters.next()),
            ' ' | '\t' if !quoted => {
                if any || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                any = false;
            }
            _ => word.push(letter),
        }
    }
    if any || !word.is_empty() {
        words.push(word);
    }
    words
}

/// The program begun, by its `exec` or by an action's, with `files`; `token`
/// lets it come to the front.
///
/// # Errors
///
/// When it is not there.
pub fn launch(
    program: &Program,
    exec: &str,
    files: &[OsString],
    token: Option<&str>,
) -> Result<()> {
    run(&program.id, &command(program, exec, files), token)
}

/// `words` run as the program `id`; `token` lets it come to the front.
///
/// # Errors
///
/// When it is not there.
pub fn run(id: &str, words: &[OsString], token: Option<&str>) -> Result<()> {
    let Some((first, rest)) = words.split_first() else {
        return Err(std::io::Error::from(std::io::ErrorKind::NotFound).into());
    };
    let mut command = begun(id, first);
    command.args(rest).current_dir(folders::home());
    command.stdin(Stdio::null()).stdout(Stdio::null());
    match token.filter(|token| !token.is_empty()) {
        Some(token) => command.env("XDG_ACTIVATION_TOKEN", token).env("DESKTOP_STARTUP_ID", token),
        None => command.env_remove("XDG_ACTIVATION_TOKEN"),
    };
    let mut child = command.spawn()?;
    aside("a program", move || _ = child.wait());
    Ok(())
}

/// `first` in a scope of its own where systemd has the session: it then does
/// not end with who began it, and is told from the others by its name.
fn begun(id: &str, first: &OsString) -> Command {
    if !Path::new("/run/systemd/system").exists() || env::var_os("BEK_NESTED").is_some() {
        return Command::new(first);
    }
    let name: String = id
        .chars()
        .map(|it| if it.is_ascii_alphanumeric() || it == '.' { it } else { '_' })
        .collect();
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--scope", "--quiet", "--collect", "--slice=app.slice"]);
    command.arg(format!("--unit=app-bek-{name}-{}", unique())).arg("--").arg(first);
    command
}

fn unique() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_micros())
}

/// The programs `words` look for, the best first: those whose title begins
/// so, then one with a word that does, then one that has them anywhere.
#[must_use]
pub fn found<'a>(programs: &'a [Program], words: &str) -> Vec<&'a Program> {
    let words = plain(words);
    let shown = programs.iter().filter(|program| !program.hidden);
    let mut ranked: Vec<(u8, &Program)> =
        shown.filter_map(|program| Some((rank(program, &words)?, program))).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, program)| program).collect()
}

fn rank(program: &Program, words: &str) -> Option<u8> {
    let title = plain(&program.title);
    let begins = |text: &str| text.split([' ', '-', '.', ';']).any(|word| word.starts_with(words));
    if title.starts_with(words) {
        Some(0)
    } else if begins(&title) {
        Some(1)
    } else if program.names.iter().any(|name| begins(&plain(name))) {
        Some(2)
    } else if title.contains(words) || program.names.iter().any(|name| plain(name).contains(words))
    {
        Some(3)
    } else {
        None
    }
}

/// Words as they are looked for: small letters, and no sign after `o` and
/// `g`, which people write in five ways.
fn plain(text: &str) -> String {
    let marks = ['ʻ', 'ʼ', '\'', '`', '‘', '’'];
    text.to_lowercase().chars().filter(|letter| !marks.contains(letter)).collect()
}

/// The program a window is of, by the name it says.
#[must_use]
pub fn of_window<'a>(programs: &'a [Program], app: &str) -> Option<&'a Program> {
    let small = app.to_lowercase();
    let by = |is: &dyn Fn(&Program) -> bool| programs.iter().find(|program| is(program));
    by(&|program| program.id == app)
        .or_else(|| by(&|program| program.class.to_lowercase() == small && !small.is_empty()))
        .or_else(|| by(&|program| program.id.to_lowercase() == small))
        // A snap's file has its name twice: `firefox_firefox`.
        .or_else(|| by(&|program| program.id.to_lowercase().split('_').next_back() == Some(&small)))
        .or_else(|| by(&|program| program.id.to_lowercase().rsplit('.').next() == Some(&small)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "[Desktop Entry]\nType=Application\nName=Files\nName[uz]=Fayllar\n\
        Name[ru]=Файлы\nKeywords=folder;manager;\nExec=nautilus --new-window %U\nIcon=files\n\
        Actions=new;\nMimeType=inode/directory;\n\n[Desktop Action new]\nName=New window\n\
        Name[uz]=Yangi oyna\nExec=nautilus -w\n";

    #[test]
    fn a_program_is_read_in_the_persons_language_and_found_in_any() {
        let program = read(FILE, "uz").unwrap();
        assert_eq!((program.title.as_str(), program.types.len()), ("Fayllar", 1));
        assert_eq!(
            program.actions,
            [Action { title: "Yangi oyna".into(), exec: "nautilus -w".into() }]
        );
        let all = [program];
        for words in ["fay", "files", "файл", "manag"] {
            assert_eq!(found(&all, words).len(), 1, "{words}");
        }
        assert_eq!(found(&all, "calc").len(), 0);
    }

    #[test]
    fn a_program_is_found_however_its_sign_is_written() {
        let program = Program { title: "Oʻyinlar".into(), ..Program::default() };
        for words in ["oʻyin", "o'yin", "oyin", "O‘YIN"] {
            assert_eq!(found(std::slice::from_ref(&program), words).len(), 1, "{words}");
        }
    }

    #[test]
    fn a_command_has_its_files_in_their_place_and_its_quotes_read() {
        let program = Program { title: "A".into(), ..Program::default() };
        let run = |exec: &str, files: &[&str]| {
            let files: Vec<OsString> = files.iter().map(OsString::from).collect();
            let words = command(&program, exec, &files);
            words.into_iter().map(|word| word.into_string().unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(run("a --open %U -x", &["1", "2"]), ["a", "--open", "1", "2", "-x"]);
        assert_eq!(run("\"/opt/my app/a\" %f", &[]), ["/opt/my app/a"]);
        assert_eq!(run("a 100%%", &["f"]), ["a", "100%", "f"], "a file it says no place for");
    }

    #[test]
    fn a_window_is_its_programs_by_its_name_or_its_class() {
        let of = |id: &str, class: &str| Program {
            id: id.into(),
            class: class.into(),
            ..Program::default()
        };
        let all = [
            of("firefox_firefox", ""),
            of("code", "Code"),
            of("org.telegram.desktop", "TelegramDesktop"),
        ];
        let found = |app: &str| of_window(&all, app).map(|program| program.id.as_str());
        assert_eq!(found("firefox"), Some("firefox_firefox"));
        assert_eq!(found("Code"), Some("code"));
        assert_eq!(found("telegramdesktop"), Some("org.telegram.desktop"));
        assert_eq!(found("nothing"), None);
    }

    #[test]
    fn a_file_for_another_desktop_or_taken_away_is_none() {
        assert_eq!(read("[Desktop Entry]\nType=Application\nName=A\nHidden=true\n", "en"), None);
        assert_eq!(
            read("[Desktop Entry]\nType=Application\nName=A\nOnlyShowIn=KDE;\n", "en"),
            None
        );
        assert_eq!(read("[Desktop Entry]\nType=Link\nName=A\n", "en"), None);
    }
}
