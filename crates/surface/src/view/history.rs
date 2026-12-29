//! What was written in a field before each change, for Ctrl+Z to bring back.

use page::dom::{Document, NodeId};

/// The most changes of a field that are kept.
const MOST: usize = 200;

/// The past of the field in focus, and what was taken back of it.
#[derive(Default)]
pub struct History {
    field: Option<NodeId>,
    past: Vec<String>,
    undone: Vec<String>,
}

impl History {
    /// The field `field` is about to be changed from `value`.
    pub fn changes(&mut self, field: NodeId, value: String) {
        if self.field != Some(field) {
            *self = Self { field: Some(field), ..Self::default() };
        }
        if self.past.last() != Some(&value) {
            self.past.push(value);
        }
        if self.past.len() > MOST {
            self.past.remove(0);
        }
        self.undone.clear();
    }

    /// The field as it was before its last change, or, `forward`, before that
    /// was taken back. Whether there was one.
    pub fn go(&mut self, document: &mut Document, field: NodeId, forward: bool) -> bool {
        if self.field != Some(field) {
            return false;
        }
        let now = document.value(field);
        let (from, to) = if forward {
            (&mut self.undone, &mut self.past)
        } else {
            (&mut self.past, &mut self.undone)
        };
        // One that changed nothing in the end is passed over.
        let Some(value) = std::iter::from_fn(|| from.pop()).find(|value| *value != now) else {
            return false;
        };
        to.push(now);
        document.type_text(field, &value).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_written_goes_back_and_forward_again() {
        let mut document = Document::new();
        document.set_markup(page::dom::ROOT, "<input id='it'>").unwrap().unwrap();
        let field = document.element_by_id("it").unwrap();
        let mut history = History::default();
        for text in ["s", "sa", "salom"] {
            history.changes(field, document.value(field));
            document.type_text(field, text).unwrap();
        }
        let mut go = |document: &mut Document, forward: bool| {
            (history.go(document, field, forward), document.value(field))
        };
        assert_eq!(go(&mut document, false), (true, "sa".to_owned()));
        assert_eq!(go(&mut document, false), (true, "s".to_owned()));
        assert_eq!(go(&mut document, true), (true, "sa".to_owned()));
        assert_eq!(go(&mut document, true), (true, "salom".to_owned()));
        assert_eq!(go(&mut document, true), (false, "salom".to_owned()));
    }
}
