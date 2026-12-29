//! The phone's tones as their notes: of notifications and of alarms, each
//! kind's first the usual one. Their names are the ones apps have them by.

use super::{Melody, Voice};

/// A notification's: each short, played once.
pub const NOTIFICATION_TONES: [Melody; 7] = [
    // A5, then D6 a moment after.
    Melody {
        name: "chime",
        voice: Voice::Plain,
        step: 20,
        steps: 26,
        notes: &[(0, 81, 7, 100), (9, 86, 11, 100)],
    },
    Melody {
        name: "drop",
        voice: Voice::Plain,
        step: 20,
        steps: 22,
        notes: &[(0, 88, 4, 60), (3, 96, 12, 100)],
    },
    Melody {
        name: "glass",
        voice: Voice::Bell,
        step: 20,
        steps: 42,
        notes: &[(0, 91, 32, 100), (4, 98, 30, 50)],
    },
    Melody {
        name: "knock",
        voice: Voice::Wood,
        step: 20,
        steps: 30,
        notes: &[(0, 67, 5, 100), (7, 67, 5, 80), (14, 72, 9, 100)],
    },
    Melody {
        name: "sparrow",
        voice: Voice::Plain,
        step: 15,
        steps: 28,
        notes: &[(0, 100, 3, 90), (4, 103, 3, 100), (8, 100, 3, 80), (14, 105, 6, 100)],
    },
    Melody {
        name: "ripple",
        voice: Voice::String,
        step: 30,
        steps: 24,
        notes: &[(0, 76, 6, 100), (2, 79, 6, 90), (4, 83, 6, 80), (6, 88, 12, 90)],
    },
    // Two notes, heard again softer, twice.
    Melody {
        name: "echo",
        voice: Voice::Flute,
        step: 30,
        steps: 24,
        notes: &[
            (0, 81, 5, 100),
            (1, 88, 5, 60),
            (7, 81, 5, 45),
            (8, 88, 5, 27),
            (14, 81, 5, 20),
            (15, 88, 5, 12),
        ],
    },
];

/// An alarm's: each played again and again until it is answered.
pub const ALARM_TONES: [Melody; 6] = [
    // E6 four times, quick.
    Melody {
        name: "beeps",
        voice: Voice::Plain,
        step: 20,
        steps: 64,
        notes: &[(0, 88, 6, 100), (10, 88, 6, 100), (20, 88, 6, 100), (30, 88, 6, 100)],
    },
    // Slow notes up G's chord, each louder than the one before.
    Melody {
        name: "dawn",
        voice: Voice::Flute,
        step: 200,
        steps: 25,
        notes: &[
            (0, 67, 4, 40),
            (3, 74, 4, 50),
            (6, 79, 4, 60),
            (9, 83, 4, 75),
            (12, 86, 4, 90),
            (15, 91, 6, 100),
            (15, 83, 6, 60),
        ],
    },
    // Four bells of D rung in two orders.
    Melody {
        name: "bells",
        voice: Voice::Bell,
        step: 150,
        steps: 28,
        notes: &[
            (0, 90, 6, 100),
            (2, 81, 6, 90),
            (4, 86, 6, 95),
            (6, 83, 8, 100),
            (12, 83, 6, 90),
            (14, 90, 6, 100),
            (16, 81, 6, 90),
            (18, 86, 9, 100),
        ],
    },
    // Two short and a long, twice, the second higher.
    Melody {
        name: "pulse",
        voice: Voice::Reed,
        step: 50,
        steps: 48,
        notes: &[
            (0, 81, 3, 90),
            (4, 81, 3, 90),
            (8, 86, 6, 100),
            (20, 81, 3, 90),
            (24, 81, 3, 90),
            (28, 88, 7, 100),
        ],
    },
    // A trill, high, and what it comes down to.
    Melody {
        name: "lark",
        voice: Voice::Plain,
        step: 30,
        steps: 62,
        notes: &[
            (0, 96, 3, 90),
            (3, 98, 3, 90),
            (6, 96, 3, 90),
            (9, 98, 3, 90),
            (12, 101, 8, 100),
            (26, 98, 3, 85),
            (29, 96, 3, 85),
            (32, 98, 3, 85),
            (35, 93, 10, 100),
        ],
    },
    // A quick step in D.
    Melody {
        name: "march",
        voice: Voice::Reed,
        step: 110,
        steps: 22,
        notes: &[
            (0, 74, 2, 100),
            (2, 81, 1, 80),
            (3, 81, 1, 80),
            (4, 79, 2, 95),
            (6, 78, 2, 95),
            (8, 74, 2, 85),
            (10, 76, 2, 85),
            (12, 81, 5, 100),
            (12, 69, 5, 60),
        ],
    },
];
