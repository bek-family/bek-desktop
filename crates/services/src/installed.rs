//! What the person installed themselves, besides what Ubuntu and Bek came
//! with, wherever it came from: packages of files and of other sites, snaps,
//! Flatpaks, and programs only put in their folders; and each taken away, by
//! who installed it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs};

use bek_protocol::folders;

use crate::programs::{self, Program};
use crate::{Result, ServiceError};

/// The desktop's own package: it is not taken away from under the person.
pub const OWN: &str = "bek-desktop";
/// Where each snap is as it runs, and the names of those Ubuntu came with.
const SNAPS: &str = "/snap";
const SEED: &str = "/var/lib/snapd/seed/seed.yaml";
/// The folders in the person's where a program has one of its own.
const SHELVES: [&str; 4] = [".local/share", ".local/opt", "Applications", ".local/bin"];
/// Those in them that are many programs', or keep more than a program.
const SHARED: [&str; 11] = [
    "applications",
    "icons",
    "flatpak",
    "bek",
    "Trash",
    "JetBrains",
    "Steam",
    "containers",
    "lutris",
    "pipx",
    "uv",
];

/// Where a program came from, and so who takes it away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A package; the site it is brought up to date from, none for one
    /// installed from a file.
    Package(Option<String>),
    Snap,
    /// A Flatpak, the person's own or every person's.
    Flatpak {
        own: bool,
    },
    /// Only files: these go to the trash.
    Files(Vec<PathBuf>),
}

/// Something installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// Its name to who installed it: `karvon-studio`.
    pub name: String,
    pub title: String,
    pub icon: String,
    pub version: String,
    pub source: Source,
}

impl Installed {
    /// What tells it from the others: a snap and a package may have one name.
    #[must_use]
    pub fn key(&self) -> String {
        let kind = match self.source {
            Source::Package(_) => "deb",
            Source::Snap => "snap",
            Source::Flatpak { .. } => "flatpak",
            Source::Files(_) => "files",
        };
        format!("{kind}:{}", self.name)
    }
}

/// A package the person has, as `apt` tells of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Package {
    name: String,
    version: String,
    site: Option<String>,
}

/// All of it, by title.
#[must_use]
pub fn all(programs: &[Program]) -> Vec<Installed> {
    let mut all = packages(programs);
    all.extend(snaps(programs));
    all.extend(flatpaks(programs));
    all.extend(files(programs));
    all.sort_by_key(|installed| installed.title.to_lowercase());
    all
}

/// What `program` says, in English; nothing, when it is not there.
fn said<S: AsRef<OsStr>>(program: &str, words: impl IntoIterator<Item = S>) -> String {
    let mut command = Command::new(program);
    command.args(words).env("LC_ALL", "C").stdin(Stdio::null()).stderr(Stdio::null());
    let output = command.output();
    output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default()
}

fn packages(programs: &[Program]) -> Vec<Installed> {
    let all = said("dpkg-query", ["-W", "-f=${Package}\n"]);
    let names: HashSet<&str> = all.lines().collect();
    if names.is_empty() {
        return Vec::new();
    }
    let ubuntus = ubuntus(&said("apt-cache", ["policy"]));
    if ubuntus.is_empty() {
        log::warn!("apt does not know Ubuntu's packages: the person's are not told from them");
        return Vec::new();
    }
    let asked = ["policy"].into_iter().chain(names);
    let others = others(&said("apt-cache", asked), &ubuntus);
    let chosen = said("apt-mark", ["showmanual"]);
    let chosen: HashSet<&str> = chosen.lines().collect();
    let shown = shown_by_package(programs);
    let own = others.into_iter().filter(|it| it.name != OWN && chosen.contains(it.name.as_str()));
    own.map(|Package { name, version, site }| {
        let program = shown.get(&name);
        Installed {
            title: program.map_or_else(|| name.clone(), |program| program.title.clone()),
            icon: program.map(|program| program.icon.clone()).unwrap_or_default(),
            source: Source::Package(site),
            name,
            version,
        }
    })
    .collect()
}

/// A line of a package's version table that names a place it comes from:
/// `500 https://dl.google.com/… stable/main amd64 Packages`.
fn place(line: &str) -> Option<(&str, &str)> {
    let mut words = line.split_whitespace();
    words.next()?.parse::<i32>().ok()?;
    let (address, part) = (words.next()?, words.next()?);
    address.contains("://").then_some((address, part))
}

/// The places Ubuntu's own packages come from, of what `apt-cache policy`
/// says of all of them; a mirror is one too.
fn ubuntus(policy: &str) -> HashSet<(String, String)> {
    let mut found = HashSet::new();
    let mut last = None;
    for line in policy.lines() {
        last = place(line).or(last);
        let is_ubuntus = line.trim_start().starts_with("release ")
            && line.split([' ', ',']).any(|word| word.starts_with("o=Ubuntu"));
        if let Some((address, part)) = last.filter(|_| is_ubuntus) {
            found.insert((address.to_owned(), part.to_owned()));
        }
    }
    found
}

/// The packages installed that are in none of Ubuntu's places.
fn others(policy: &str, ubuntus: &HashSet<(String, String)>) -> Vec<Package> {
    let mut found: Vec<(Package, bool)> = Vec::new();
    for line in policy.lines() {
        if let Some(name) = line.strip_suffix(':').filter(|name| !name.starts_with(' ')) {
            let name = name.to_owned();
            found.push((Package { name, version: String::new(), site: None }, false));
            continue;
        }
        let Some((package, is_ubuntus)) = found.last_mut() else {
            continue;
        };
        if let Some(version) = line.trim_start().strip_prefix("Installed: ") {
            version.clone_into(&mut package.version);
        } else if let Some((address, part)) = place(line) {
            *is_ubuntus |= ubuntus.contains(&(address.to_owned(), part.to_owned()));
            let site = address.split('/').nth(2).unwrap_or(address);
            package.site.get_or_insert_with(|| site.to_owned());
        }
    }
    let is_there = |package: &Package| !matches!(package.version.as_str(), "" | "(none)");
    let own = found.into_iter().filter(|(package, ubuntus)| !ubuntus && is_there(package));
    own.map(|(package, _)| package).collect()
}

/// The program each package shows among the programs, by the package's name:
/// that whose file or, for one that made its file as it was installed, whose
/// command is of it.
fn shown_by_package(programs: &[Program]) -> HashMap<String, &Program> {
    let shown: Vec<&Program> = programs.iter().filter(|program| !program.hidden).collect();
    let mut found = HashMap::new();
    let by_file = owners(&said("dpkg", files_asked(shown.iter().map(|it| it.file.clone()))));
    let mut left = Vec::new();
    for program in shown {
        match by_file.get(&program.file) {
            Some(package) => _ = found.entry(package.clone()).or_insert(program),
            None => left.extend(binary(program).map(|binary| (binary, program))),
        }
    }
    let by_command = owners(&said("dpkg", files_asked(left.iter().map(|it| it.0.clone()))));
    for (binary, program) in left {
        if let Some(package) = by_command.get(&binary) {
            found.entry(package.clone()).or_insert(program);
        }
    }
    found
}

fn files_asked(files: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    [PathBuf::from("-S"), PathBuf::from("--")].into_iter().chain(files).collect()
}

/// Whose each file is, of what `dpkg -S` says: `karvon-studio: /usr/…`.
fn owners(said: &str) -> HashMap<PathBuf, String> {
    let line = |line: &str| {
        let (names, file) = line.split_once(": ")?;
        let name = names.split(',').next()?.split(':').next()?;
        Some((PathBuf::from(file), name.to_owned()))
    };
    said.lines().filter_map(line).collect()
}

/// The file the program runs, where that is.
fn binary(program: &Program) -> Option<PathBuf> {
    let words = programs::command(program, &program.exec, &[]);
    let first = PathBuf::from(words.first()?);
    if first.is_absolute() {
        return first.is_file().then_some(first);
    }
    let path = env::var_os("PATH")?;
    env::split_paths(&path).map(|folder| folder.join(&first)).find(|file| file.is_file())
}

fn snaps(programs: &[Program]) -> Vec<Installed> {
    let seed = fs::read_to_string(SEED).unwrap_or_default();
    let came: HashSet<&str> =
        seed.lines().filter_map(|line| line.trim().strip_prefix("name: ")).collect();
    let folders = fs::read_dir(SNAPS).into_iter().flatten().flatten();
    let read = |entry: fs::DirEntry| {
        let about = fs::read_to_string(entry.path().join("current/meta/snap.yaml")).ok()?;
        let (name, version) = snap_of(&about)?;
        if came.contains(name.as_str()) {
            return None;
        }
        let of = format!("{name}_");
        let program = programs.iter().find(|it| !it.hidden && it.id.starts_with(&of));
        Some(Installed {
            title: program.map_or_else(|| name.clone(), |program| program.title.clone()),
            icon: program.map(|program| program.icon.clone()).unwrap_or_default(),
            name,
            version,
            source: Source::Snap,
        })
    };
    folders.filter_map(read).collect()
}

/// A snap's name and version, of its `snap.yaml`; none for one that has no
/// programs of its own, or only lends others what they run on.
fn snap_of(about: &str) -> Option<(String, String)> {
    let top = |key: &str| {
        let value = about.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?;
        Some(value.trim().trim_matches(['\'', '"']).to_owned())
    };
    let kind = top("type").unwrap_or_else(|| "app".to_owned());
    let slots = about.split("\nslots:").nth(1).unwrap_or_default();
    let slots = slots.lines().skip(1).take_while(|line| line.starts_with([' ', '-']));
    let lends = slots.into_iter().any(|line| line.trim() == "interface: content");
    if kind != "app" || top("apps").is_none() || lends {
        return None;
    }
    Some((top("name")?, top("version").unwrap_or_default()))
}

fn flatpaks(programs: &[Program]) -> Vec<Installed> {
    let columns = "--columns=application,name,version,installation";
    let said = said("flatpak", ["list", "--app", columns]);
    let read = |line: &str| {
        let mut words = line.split('\t');
        let (name, title) = (words.next()?.to_owned(), words.next()?.to_owned());
        let (version, own) = (words.next()?.to_owned(), words.next()? == "user");
        let program = programs.iter().find(|program| program.id == name);
        Some(Installed {
            title: program.map_or(title, |program| program.title.clone()),
            icon: program.map(|program| program.icon.clone()).unwrap_or_default(),
            name,
            version,
            source: Source::Flatpak { own },
        })
    };
    said.lines().filter_map(read).collect()
}

/// The programs that are only in the person's folders. Bek's own apps are the
/// store's, and a file that is there in the place of the system's is that
/// program's.
fn files(programs: &[Program]) -> Vec<Installed> {
    let entries = folders::own_share().join("applications");
    let systems = |id: &str| {
        let file = format!("applications/{id}.desktop");
        folders::shares().iter().skip(1).any(|share| share.join(&file).is_file())
    };
    let own = programs.iter().filter(|program| {
        !program.hidden
            && program.file.starts_with(&entries)
            && !program.id.starts_with("dev.bek.")
            && !systems(&program.id)
    });
    own.map(|program| Installed {
        name: program.id.clone(),
        title: program.title.clone(),
        icon: program.icon.clone(),
        version: String::new(),
        source: Source::Files(files_of(program, programs, &folders::home())),
    })
    .collect()
}

/// What goes with the program: its `.desktop` file; and what it runs, where
/// that is plainly its own, and no other program's.
fn files_of(program: &Program, all: &[Program], home: &Path) -> Vec<PathBuf> {
    let runs = |program: &Program| {
        let words = programs::command(program, &program.exec, &[]);
        words.first().map(PathBuf::from).unwrap_or_default()
    };
    let mut files = vec![program.file.clone()];
    if let Some(own) = own_place(&runs(program), home) {
        let others = all.iter().filter(|other| other.id != program.id);
        if !others.into_iter().any(|other| runs(other).starts_with(&own)) {
            files.push(own);
        }
    }
    files
}

/// The folder a program in the person's folders has of its own, or its one
/// file: `~/.local/share/sis` of `~/.local/share/sis/sis`.
fn own_place(binary: &Path, home: &Path) -> Option<PathBuf> {
    let shelf = SHELVES.iter().map(|shelf| home.join(shelf)).find(|it| binary.starts_with(it));
    let Some(shelf) = shelf else {
        let image = binary.extension().is_some_and(|it| it.eq_ignore_ascii_case("appimage"));
        return (image && binary.starts_with(home)).then(|| binary.to_owned());
    };
    let first = binary.strip_prefix(&shelf).ok()?.components().next()?;
    let is_shared = SHARED.iter().any(|name| first.as_os_str() == *name);
    (!is_shared).then(|| shelf.join(first))
}

/// The packages that would go with it: those that need it. The desktop may be
/// among them ([`OWN`]).
#[must_use]
pub fn goes_with(installed: &Installed) -> Vec<String> {
    if !matches!(installed.source, Source::Package(_)) {
        return Vec::new();
    }
    let said = said("apt-get", ["-s", "remove", "--", &installed.name]);
    gone(&said).into_iter().filter(|name| *name != installed.name).collect()
}

/// What `apt-get -s` says it would take away: `Remv karvon-studio [0.17]`.
fn gone(said: &str) -> Vec<String> {
    let names = said.lines().filter_map(|line| line.strip_prefix("Remv ")?.split(' ').next());
    names.map(|name| name.split(':').next().unwrap_or(name).to_owned()).collect()
}

/// It taken away; the system asks for an administrator's password where it is
/// to. Whether it was: not when the person did not give it.
///
/// # Errors
///
/// When who installed it does not take it away.
pub fn remove(installed: &Installed) -> Result<bool> {
    let name = installed.name.as_str();
    let mut command = match &installed.source {
        Source::Package(_) => {
            let mut command = Command::new("pkexec");
            command.args(["apt-get", "-y", "remove", "--", name]);
            command
        }
        Source::Snap => {
            let mut command = Command::new("pkexec");
            command.args(["snap", "remove", "--", name]);
            command
        }
        Source::Flatpak { own } => {
            let whose = if *own { "--user" } else { "--system" };
            let mut command = Command::new("flatpak");
            command.args(["uninstall", "-y", "--noninteractive", whose, name]);
            command
        }
        Source::Files(files) => {
            let mut command = Command::new("gio");
            command.args(["trash", "--"]).args(files);
            command
        }
    };
    let output = command.stdin(Stdio::null()).stdout(Stdio::null()).output()?;
    let said = String::from_utf8_lossy(&output.stderr);
    match output.status.code() {
        Some(0) => Ok(true),
        // `pkexec`'s own: the person closed the question, or may not.
        Some(126 | 127) if command.get_program() == "pkexec" => Ok(false),
        _ => Err(ServiceError::Answer(said.trim().to_owned())),
    }
}

/// Those of the list by where they came from, for a page to group them.
#[must_use]
pub fn grouped(all: &[Installed]) -> BTreeMap<u8, Vec<&Installed>> {
    let mut groups: BTreeMap<u8, Vec<&Installed>> = BTreeMap::new();
    for installed in all {
        let place = match installed.source {
            Source::Package(_) => 0,
            Source::Snap => 1,
            Source::Flatpak { .. } => 2,
            Source::Files(_) => 3,
        };
        groups.entry(place).or_default().push(installed);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: &str = "Package files:
 100 /var/lib/dpkg/status
     release a=now
 500 http://uz.archive.ubuntu.com/ubuntu resolute/main amd64 Packages
     release v=26.04,o=Ubuntu,a=resolute,n=resolute,l=Ubuntu,c=main,b=amd64
     origin uz.archive.ubuntu.com
 500 https://dl.google.com/linux/chrome-stable/deb stable/main amd64 Packages
     release v=1.0,o=Google LLC,a=stable,n=stable,l=Google,c=main,b=amd64
     origin dl.google.com
";
    const PACKAGES: &str = "karvon-studio:
  Installed: 0.17.7+1
  Candidate: 0.17.7+1
  Version table:
 *** 0.17.7+1 100
        100 /var/lib/dpkg/status
google-chrome-stable:
  Installed: 159.0-1
  Candidate: 160.0-1
  Version table:
     160.0-1 500
        500 https://dl.google.com/linux/chrome-stable/deb stable/main amd64 Packages
 *** 159.0-1 100
        100 /var/lib/dpkg/status
vim:
  Installed: 9.1
  Candidate: 9.2
  Version table:
     9.2 500
        500 http://uz.archive.ubuntu.com/ubuntu resolute/main amd64 Packages
 *** 9.1 100
        100 /var/lib/dpkg/status
gone:
  Installed: (none)
  Candidate: 1.0
  Version table:
";

    #[test]
    fn what_no_place_of_ubuntus_has_is_the_persons() {
        let found = others(PACKAGES, &ubuntus(PLACES));
        let package = |name: &str, version: &str, site: Option<&str>| Package {
            name: name.to_owned(),
            version: version.to_owned(),
            site: site.map(str::to_owned),
        };
        let expected = [
            package("karvon-studio", "0.17.7+1", None),
            package("google-chrome-stable", "159.0-1", Some("dl.google.com")),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_snap_others_run_on_is_no_program() {
        let app = "name: postman\nversion: '11.7'\napps:\n  postman:\n    command: a\n\
                   slots:\n  mpris:\n    interface: mpris\n";
        assert_eq!(snap_of(app), Some(("postman".to_owned(), "11.7".to_owned())));
        assert_eq!(snap_of("name: core24\ntype: base\nversion: 1\n"), None);
        let lends = "name: mesa\nversion: 1\napps:\n  a:\n    command: a\n\
                     slots:\n  gpu:\n    interface: content\nplugs: {}\n";
        assert_eq!(snap_of(lends), None);
    }

    #[test]
    fn a_programs_own_folder_goes_with_it_and_a_shared_one_stays() {
        let home = Path::new("/home/me");
        let place = |path: &str| own_place(Path::new(path), home);
        let is = |path: &str| Some(PathBuf::from(path));
        assert_eq!(place("/home/me/.local/share/sis/bin/sis"), is("/home/me/.local/share/sis"));
        assert_eq!(place("/home/me/.local/bin/nimadir"), is("/home/me/.local/bin/nimadir"));
        assert_eq!(place("/home/me/Downloads/A.AppImage"), is("/home/me/Downloads/A.AppImage"));
        assert_eq!(place("/home/me/work/project/run.sh"), None, "it may be their work");
        assert_eq!(place("/home/me/.local/share/bek/run"), None);
        assert_eq!(place("/usr/bin/python3"), None);
    }

    #[test]
    fn a_folder_two_programs_have_stays_as_one_goes() {
        let home = Path::new("/home/me");
        let program = |id: &str, exec: &str| Program {
            id: id.to_owned(),
            file: home.join(format!(".local/share/applications/{id}.desktop")),
            exec: exec.to_owned(),
            ..Program::default()
        };
        let all = [
            program("browser", "/home/me/.local/bin/browser %U"),
            program("browser.app", "/home/me/.local/bin/browser --app a"),
            program("sis", "/home/me/.local/share/sis/sis %F"),
        ];
        assert_eq!(files_of(&all[0], &all, home), [all[0].file.clone()]);
        let own = home.join(".local/share/sis");
        assert_eq!(files_of(&all[2], &all, home), [all[2].file.clone(), own]);
    }

    #[test]
    fn who_has_a_file_and_what_goes_is_read_by_name() {
        let said = "chittak, other: /opt/a\nlibc6:amd64: /usr/lib/b\ndpkg-query: no path\n";
        let owners = owners(said);
        assert_eq!(owners.get(Path::new("/opt/a")).map(String::as_str), Some("chittak"));
        assert_eq!(owners.get(Path::new("/usr/lib/b")).map(String::as_str), Some("libc6"));
        let said = "Reading…\nRemv kerio [1]\nRemv libssl1.1:amd64 [1.1]\nInst a\n";
        assert_eq!(gone(said), ["kerio", "libssl1.1"]);
    }
}
