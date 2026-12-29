//! The password as it is written: nowhere but here, and wiped as it goes.

use zeroize::Zeroizing;

/// More than any password is: the letters never move to a larger place,
/// which would leave a copy where they were.
const MOST: usize = 512;

/// What was written so far.
pub struct Typed(Zeroizing<String>);

impl Default for Typed {
    fn default() -> Self {
        Self(Zeroizing::new(String::with_capacity(MOST)))
    }
}

impl Typed {
    pub fn write(&mut self, text: &str) {
        let text = text.chars().filter(|letter| !letter.is_control());
        for letter in text {
            if self.0.len() + letter.len_utf8() <= MOST {
                self.0.push(letter);
            }
        }
    }

    pub fn erase(&mut self) {
        self.0.pop();
    }

    pub fn clear(&mut self) {
        // The letters are overwritten as the old one goes.
        *self = Self::default();
    }

    /// How many letters there are, which is all a page may know.
    #[must_use]
    pub fn count(&self) -> usize {
        self.0.chars().count()
    }

    /// The password, once: here it is gone.
    #[must_use]
    pub fn take(&mut self) -> Zeroizing<String> {
        std::mem::take(self).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_written_erased_and_given_once() {
        let mut typed = Typed::default();
        typed.write("oʻzim\n\t1");
        assert_eq!(typed.count(), 6);
        typed.erase();
        assert_eq!(typed.take().as_str(), "oʻzim");
        assert_eq!(typed.count(), 0);
    }

    #[test]
    fn its_letters_never_move_to_a_larger_place() {
        let mut typed = Typed::default();
        let at = typed.0.as_ptr();
        (0..MOST).for_each(|_| typed.write("ab"));
        assert_eq!((typed.0.as_ptr(), typed.0.len()), (at, MOST));
    }
}
