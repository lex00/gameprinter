//! The worlds a breadth or best first search still has to go on from
//! ([`crate::reach`], [`crate::roam`], [`crate::difficulty`],
//! [`crate::finish`]; GitHub issue 354). A search keeps thousands of
//! places, and a world may hold a game's own block of many KiB, so a world
//! is kept only until its place is gone on from: after that a search needs
//! where the place is and how it was come to, which it keeps itself.

use gp_sim::World;

/// The worlds of a search's places, by the order they were found in.
#[derive(Default)]
pub(crate) struct Places {
    worlds: Vec<Option<World>>,
    held: usize,
    most: usize,
}

impl Places {
    /// A search's places, with the first.
    pub fn from(start: World) -> Self {
        let mut p = Self::default();
        p.push(start);
        p
    }

    /// Keeps a place's world, and gives its number.
    pub fn push(&mut self, w: World) -> usize {
        self.worlds.push(Some(w));
        self.held += 1;
        self.most = self.most.max(self.held);
        self.worlds.len() - 1
    }

    /// The world of place `i`, to go on from: it is kept no longer.
    pub fn take(&mut self, i: usize) -> World {
        self.held -= 1;
        self.worlds[i].take().expect("a place is gone on from once")
    }

    /// The most worlds kept at one time.
    pub fn most(&self) -> usize {
        self.most
    }
}
