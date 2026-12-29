//! Who sits before the computer.

/// The person's name on the system: `ali`.
#[must_use]
pub fn name() -> Option<String> {
    field(0)
}

/// What the person is called: `Ali Valiyev`; their name on the system, when
/// that is not said.
#[must_use]
pub fn called() -> Option<String> {
    let full = field(4).map(|about| about.split(',').next().unwrap_or_default().to_owned());
    full.filter(|name| !name.is_empty()).or_else(name)
}

fn field(at: usize) -> Option<String> {
    let people = std::fs::read_to_string("/etc/passwd").ok()?;
    field_of(&people, rustix::process::getuid().as_raw(), at)
}

/// A field of the line `id` has among `people`, as `/etc/passwd` has them.
pub(crate) fn field_of(people: &str, id: u32, at: usize) -> Option<String> {
    let mut lines = people.lines().map(|line| line.split(':').collect::<Vec<_>>());
    let line = lines.find(|line| line.get(2).and_then(|own| own.parse().ok()) == Some(id))?;
    line.get(at).map(|field| (*field).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_persons_line_is_found_by_their_number() {
        let people =
            "root:x:0:0:root:/root:/bin/bash\nali:x:1000:1000:Ali,,,:/home/ali:/bin/bash\n";
        assert_eq!(field_of(people, 1000, 0).as_deref(), Some("ali"));
        assert_eq!(field_of(people, 1000, 4).as_deref(), Some("Ali,,,"));
        assert_eq!(field_of(people, 7, 0), None);
    }
}
