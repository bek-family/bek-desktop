//! The shell's pages.

pub mod centre;
pub mod clips;
pub mod dock;
pub mod launcher;
pub mod leave;
pub mod level;
pub mod menu;
pub mod panel;
pub mod power;
pub mod quick;
pub mod ring;
pub mod share;
pub mod shoot;
pub mod spaces;
pub mod switcher;
pub mod toasts;

use bek_sdk::ui::{Node, icon};

/// The look of all of them.
pub const STYLE: &str = include_str!("../../ui/shell.css");

/// A page whose card is at its foot or its middle: a click beside the card is
/// `beside`, one on it nothing of the page's.
fn over<M: Clone + 'static>(class: &str, card: Node<M>, (beside, nothing): (M, M)) -> Node<M> {
    Node::new("x-popup").class(class).child(card.on_tap(nothing)).on_tap(beside)
}

/// A button of an icon alone, said to a screen reader by `name`.
fn round<M: Clone + 'static>(glyph: &str, name: String, message: M) -> Node<M> {
    Node::new("x-round")
        .attr("role", "button")
        .attr("aria-label", name)
        .child(icon(glyph))
        .on_tap(message)
}
