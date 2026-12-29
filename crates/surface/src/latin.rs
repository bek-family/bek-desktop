//! The letter a key has on a Latin keyboard, by where it is: a shortcut is
//! the same key whatever is typed with it (Ctrl+C with the Russian layout).

/// The kernel's codes (input-event-codes.h) of the keyboard's rows, each from
/// its first key.
const ROWS: [(u32, &str); 4] =
    [(2, "1234567890-="), (16, "qwertyuiop[]"), (30, "asdfghjkl;'"), (44, "zxcvbnm,./")];

/// The letter, digit or sign on the key of `code`.
pub fn letter_of(code: u32) -> Option<char> {
    ROWS.iter().find_map(|(first, row)| row.chars().nth(code.checked_sub(*first)? as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_its_latin_letter_by_its_place() {
        assert_eq!([46, 45, 47, 30, 44].map(letter_of), ['c', 'x', 'v', 'a', 'z'].map(Some));
        assert_eq!(letter_of(2), Some('1'));
        assert_eq!([1, 28, 57, 300].map(letter_of), [None; 4], "Esc, Enter, Space, a media key");
    }
}
