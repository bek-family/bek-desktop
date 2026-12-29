//! What comes to the app from elsewhere — D-Bus, a dialog, the computer's
//! sound and camera — each on a thread of its own, told to the one that has
//! the app.

use std::sync::mpsc::{Receiver, Sender, channel};

use apphost::{AlarmAnswer, Made, Picked, Skip};
use bek_protocol::bus::{Said, Shared};
use bek_surface::Waker;

/// Something for the app, or for its window.
#[derive(Debug)]
pub enum Message {
    /// The app opened again: its window to the front, by this leave.
    Forward(String),
    Argument(String),
    Shared(Shared),
    /// The moment it asked to be woken at.
    Wake,
    AlarmAnswered(AlarmAnswer),
    /// Something every program is told of.
    Said(Said),
    Picked(u32, Picked),
    /// The computer's place, for one that may know it; none, when it is not
    /// found.
    Place(Option<(f64, f64)>),
    /// Next or Previous, on the keyboard or the headphones.
    Skip(Skip),
    PlayPause,
    /// A video cut or made smaller came so far.
    Made(u32, Made),
    /// A frame of a video for its picture of that number.
    FilmPicture(u32, (u32, u32), Vec<u8>),
}

/// Where messages are put, from any thread: the app's is woken for each.
#[derive(Clone)]
pub struct Post {
    sender: Sender<Message>,
    waker: Waker,
}

impl Post {
    pub fn new(waker: Waker) -> (Self, Receiver<Message>) {
        let (sender, receiver) = channel();
        (Self { sender, waker }, receiver)
    }

    pub fn put(&self, message: Message) {
        if self.sender.send(message).is_ok() {
            self.waker.wake();
        }
    }

    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }
}
