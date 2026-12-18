//! A theme's records (GitHub issue 206, the first half of 196): what gp
//! keeps of a theme in its source folder (`GAME/themes/THEME-src`), read,
//! written and checked here, with no command and no paid call.
//!
//! - [`picture`]: the one record of a picture a theme draws in a sprite's
//!   place, made by a call, drawn, derived or adopted. A pose and an
//!   element are both written as one (`gp-pose 2`, `gp-element 2`).
//! - [`pose`] and [`element`]: the views the pose editor's and the element
//!   commands' code works on, turned into and out of a picture record.
//! - [`sheets`]: the sheets' plan, its cells derived from the pictures'
//!   `[draws]`.
//! - [`theme`]: the theme's own settings (`palette`, `pixel_scale`).
//! - [`actor`]: an actor, a thing of its own the theme draws from sprites
//!   (GitHub issue 169), and the art.txt lines made from it.
//! - [`behaviour`]: what an actor shows when something happens that the
//!   original doesn't show the same way, its lines of art.txt and its
//!   approval (GitHub issue 169).
//! - [`room`]: a room, the background layer (GitHub issue 207).
//! - [`build`]: the theme's built files (art.txt, the made-from and
//!   frame-check facts) cut onto the records and made from them again
//!   (GitHub issue 208).
//! - [`sound`]: a sound's record, of the picture record's shape (GitHub
//!   issue 179); the format alone.
//! - [`verdict`]: the one verdict type, every approval-like fact of a
//!   theme by the person or a check (GitHub issue 209).

pub mod actor;
pub mod behaviour;
pub mod build;
pub mod element;
pub mod picture;
pub mod pose;
pub mod room;
pub mod sheets;
pub mod sound;
pub mod theme;
pub mod verdict;
